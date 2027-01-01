//! D-1665. Entry updates to copiable values (CR 613.2a).
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Aviary Maker\nManaCost:0\nTypes:Creature Wizard\nPT:2/2
R:Event$ Moved | ValidCard$ Permanent.Historic+YouCtrl | ActiveZones$ Battlefield | Destination$ Battlefield | ReplaceWith$ Wings | Layer$ Copy | ReplacementResult$ Updated | Description$ Text.
SVar:Wings:DB$ Clone | Defined$ ReplacedCard | CloneTarget$ ReplacedCard | SetPower$ 4 | SetToughness$ 6 | AddTypes$ Creature & Bird\nOracle:Text.";
const BLUE: &str = "Name:Test Blue Disk\nManaCost:0\nTypes:Artifact\nOracle:";
const TREE: &str = "Name:Test Old Tree\nManaCost:0\nTypes:Legendary Enchantment\nOracle:";
const FOX: &str = "Name:Test Rose Fox\nManaCost:0\nTypes:Creature Fox\nPT:3/2\nOracle:";
const MODEL: &str =
    "Name:Test Striped Tool\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:";
const COPY: &str = "Name:Test Sky Mirror\nManaCost:0\nTypes:Artifact Creature Illusion\nPT:1/1
K:ETBReplacement:Copy:Take:Optional
SVar:Take:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const OBSERVE:&str="Name:Test Skynet\nManaCost:0\nTypes:Enchantment
R:Event$ Moved | ValidCard$ Creature.Bird | Destination$ Battlefield | ReplaceWith$ Rest | ReplacementResult$ Updated | ActiveZones$ Battlefield | Description$ Text.
SVar:Rest:DB$ Tap | ETB$ True | Defined$ ReplacedCard
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Bird | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.
SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const KILL: &str = "Name:Test Gray Bolt\nManaCost:0\nTypes:Instant
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Brass Coil\nManaCost:no cost\nTypes:Artifact\nOracle:";
const MAKE: &str = "Name:Test Twin Coils\nManaCost:0\nTypes:Sorcery
A:SP$ Token | TokenScript$ test_coil | TokenAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CDA:&str="Name:Test Living Flask\nManaCost:0\nTypes:Artifact Creature Golem\nPT:*/*
S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ N | SetToughness$ N | Description$ Text.
SVar:N:Count$Valid Creature.YouCtrl\nOracle:Text.";
const DOUBLE: &str = "Name:Test Brass Marble\nManaCost:2\nTypes:Artifact
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Bright Bead
ManaCost:no cost
Types:Artifact
Oracle:";

fn game(owner: PlayerId, hand: &[&str]) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                SOURCE, BLUE, TREE, FOX, MODEL, COPY, OBSERVE, KILL, MAKE, CDA, DOUBLE,
            ],
            &[("test_coil", TOKEN)],
        ),
        1665,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    let source = sc.card(owner, Battlefield, "Test Aviary Maker");
    sc.cards(A, Hand, hand);
    (sc, source)
}
fn bird(s: &Script, id: ObjectId) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Creature) && c.subtypes.iter().any(|kind| kind == "Bird"));
    assert_eq!((c.power, c.toughness), (Some(4), Some(6)));
}
fn mirror(s: &mut Script, id: ObjectId) -> ObjectId {
    s.cast("Test Sky Mirror").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    s.pick("copy", |_, o| *o == OptionDesc::Card { card: id });
    s.find(A, Battlefield, "Test Sky Mirror").unwrap()
}
#[test]
fn updated_entry_is_seen_by_later_replacements_and_triggers() {
    let (mut sc, source) = game(A, &["Test Blue Disk", "Test Old Tree", "Test Rose Fox"]);
    sc.card(A, Battlefield, "Test Skynet");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    for term in [
        "historic permanent you control",
        "4/6 Bird creature",
        "in addition",
    ] {
        assert!(text.contains(term), "{text}");
    }
    let life = s.st.player(A).life;
    for (i, (name, ty)) in [
        ("Test Blue Disk", CardType::Artifact),
        ("Test Old Tree", CardType::Enchantment),
    ]
    .into_iter()
    .enumerate()
    {
        s.cast(name).pay().pass_all();
        let id = s.find(A, Battlefield, name).unwrap();
        bird(&s, id);
        assert!(chars(&s.st, id).is(ty));
        assert!(s.st.object(id).tapped);
        s.pass_all();
        assert_eq!(s.st.player(A).life, life + 3 * (i as i32 + 1));
    }
    s.cast("Test Rose Fox").pay().pass_all();
    let fox = s.find(A, Battlefield, "Test Rose Fox").unwrap();
    assert_eq!(chars(&s.st, fox).power, Some(3));
    assert!(!s.st.object(fox).tapped);
}
#[test]
fn opponent_entries_do_not_qualify() {
    let (sc, _) = game(B, &["Test Blue Disk"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Blue Disk").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Blue Disk").unwrap();
    assert!(!chars(&s.st, id).is(CardType::Creature));
}
#[test]
fn actual_copy_is_chosen_first_and_rechecked() {
    for yes in [true, false] {
        let (mut sc, _) = game(A, &["Test Sky Mirror"]);
        let model = sc.card(
            B,
            Battlefield,
            if yes {
                "Test Striped Tool"
            } else {
                "Test Rose Fox"
            },
        );
        let mut s = Script::new(sc.build());
        let entrant = mirror(&mut s, model);
        let c = chars(&s.st, entrant);
        if yes {
            bird(&s, entrant);
            assert!(c.is(CardType::Artifact) && c.subtypes.iter().any(|t| t == "Construct"));
        } else {
            assert!(!c.is(CardType::Artifact));
            assert_eq!(c.power, Some(3));
        }
    }
}
#[test]
fn tokens_keep_the_update_and_another_copy_receives_it_after_the_source_leaves() {
    let (sc, source) = game(A, &["Test Twin Coils", "Test Gray Bolt", "Test Sky Mirror"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Coils").pay().pass_all();
    s.cast("Test Gray Bolt")
        .target_object(source)
        .pay()
        .pass_all();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    let tokens =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.st.object(*id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 2);
    for &id in &tokens {
        bird(&s, id);
    }
    let copy = mirror(&mut s, tokens[0]);
    bird(&s, copy);
    assert!(chars(&s.st, copy).is(CardType::Artifact));
}
#[test]
fn printed_characteristic_defining_ability_still_applies_in_layer_seven() {
    let (sc, _) = game(A, &["Test Living Flask"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Living Flask").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Living Flask").unwrap();
    let c = chars(&s.st, id);
    assert!(c.subtypes.iter().any(|kind| kind == "Bird"));
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
}
#[test]
fn physical_back_keeps_front_mana_value_but_a_copy_does_not() {
    let (mut sc, source) = game(
        A,
        &["Test Brass Marble", "Test Gray Bolt", "Test Sky Mirror"],
    );
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Brass Marble").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Brass Marble").unwrap();
    s.cast("Test Gray Bolt")
        .target_object(source)
        .pay()
        .pass_all();
    s.activate("Test Brass Marble").pay().pass_all();
    bird(&s, id);
    let c = chars(&s.st, id);
    assert_eq!(c.name, "Test Bright Bead");
    assert_eq!(c.mana_value(), 2);
    let view = engine_core::player_view(&s.st, B);
    let seen = view.battlefield.iter().find(|v| v.id == id).unwrap();
    assert_eq!(seen.face, 1);
    assert!(seen.printed.is_none());
    let copy = mirror(&mut s, id);
    bird(&s, copy);
    assert_eq!(chars(&s.st, copy).mana_value(), 0);
}
#[test]
fn distinct_models_nonconstant_stats_and_extra_fields_stay_blocked() {
    for (old, new) in [
        ("Defined$ ReplacedCard", "Defined$ Self"),
        ("CloneTarget$ ReplacedCard", "CloneTarget$ Self"),
        ("Power$ 4", "Power$ X"),
        ("Creature & Bird", "Creature & Plains"),
        ("Creature & Bird", "Creature & Bird | NonLegendary$ True"),
        ("Layer$ Copy", "Layer$ Control"),
        ("Layer$ Copy", "Layer$ Copy | Optional$ True"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
