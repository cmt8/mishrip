//! D-100 part 1: a filter that asks for two card types at once ("Creature.Artifact" is an
//! artifact creature: both). Invented cards in Forge's script format, compiled the way real
//! ones are, then played.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 31);
    for p in [P0, PlayerId(1)] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all().keep_graveyard_order();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name)
        .collect()
}

fn gizmo() -> String {
    card("Test Cogwork Gizmo", "1", "Artifact", "")
}
fn golem() -> String {
    card(
        "Test Cogwork Golem",
        "3",
        "Artifact Creature Golem",
        "PT:2/2",
    )
}
fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}
fn dryad() -> String {
    card("Test Dryad", "no cost", "Land Creature Dryad", "PT:1/1")
}

fn wreck(filter: &str) -> String {
    card(
        "Test Wreck",
        "2",
        "Sorcery",
        &format!("A:SP$ DestroyAll | ValidCards$ {filter} | SpellDescription$ Text."),
    )
}

fn run_wreck(filter: &str) -> Script {
    let mut sc = scenario(&[wreck(filter), gizmo(), golem(), bear(), dryad()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Cogwork Gizmo",
            "Test Cogwork Golem",
            "Test Grizzly",
            "Test Dryad",
        ],
    );
    sc.card(P0, Zone::Hand, "Test Wreck");
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    s
}

// CR 205.2a (2026-11-06): an object can have several card types. "Artifact creatures" are
// the objects that are both: not a noncreature artifact, not a nonartifact creature.
#[test]
fn an_artifact_creature_is_both() {
    for filter in [
        "Creature.Artifact",
        "Artifact.Creature",
        "Permanent.Artifact+Creature",
    ] {
        let s = run_wreck(filter);
        assert!(named(&s, "Test Cogwork Golem").is_empty(), "{filter}");
        assert_eq!(
            named(&s, "Test Cogwork Gizmo").len(),
            1,
            "{filter}: noncreature artifact"
        );
        assert_eq!(
            named(&s, "Test Grizzly").len(),
            1,
            "{filter}: nonartifact creature"
        );
        assert_eq!(named(&s, "Test Dryad").len(), 1, "{filter}");
    }
}

// CR 205.2a: a land creature is a land and a creature.
#[test]
fn a_land_creature_is_both() {
    let s = run_wreck("Creature.Land");
    assert!(named(&s, "Test Dryad").is_empty());
    assert_eq!(named(&s, "Test Grizzly").len(), 1);
    assert_eq!(named(&s, "Plains").len(), 2);
}

// A negation after the head keeps its meaning: "nonartifact creatures".
#[test]
fn a_negated_type_after_the_head_is_unchanged() {
    let s = run_wreck("Creature.nonArtifact");
    assert_eq!(named(&s, "Test Cogwork Golem").len(), 1);
    assert!(named(&s, "Test Grizzly").is_empty());
}

fn flat() -> String {
    card("Test Cogwork Flat", "no cost", "Artifact Land", "")
}

// "Creature.Artifact,Land.Artifact": alternatives that share the other type are one
// selector: an artifact that is a creature or a land.
#[test]
fn alternatives_that_share_the_second_type() {
    let mut sc = scenario(&[
        wreck("Creature.Artifact,Land.Artifact"),
        gizmo(),
        golem(),
        flat(),
        dryad(),
    ]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Cogwork Gizmo",
            "Test Cogwork Golem",
            "Test Cogwork Flat",
            "Test Dryad",
        ],
    );
    sc.card(P0, Zone::Hand, "Test Wreck");
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, "Test Cogwork Golem").is_empty());
    assert!(named(&s, "Test Cogwork Flat").is_empty());
    assert_eq!(named(&s, "Test Cogwork Gizmo").len(), 1);
    assert_eq!(
        named(&s, "Test Dryad").len(),
        1,
        "a land creature, not an artifact"
    );
}

// D-104: alternatives of the same type with different second types ("artifact creature or
// land creature") are one selector too: a creature, and an artifact or a land.
#[test]
fn alternatives_with_different_second_types() {
    for filter in [
        "Creature.Artifact,Creature.Land",
        "Artifact.Creature,Land.Creature",
        "Creature.Artifact,Land.Creature",
    ] {
        let s = run_wreck(filter);
        assert!(named(&s, "Test Cogwork Golem").is_empty(), "{filter}");
        assert!(named(&s, "Test Dryad").is_empty(), "{filter}");
        assert_eq!(
            named(&s, "Test Grizzly").len(),
            1,
            "{filter}: a plain creature"
        );
        assert_eq!(
            named(&s, "Test Cogwork Gizmo").len(),
            1,
            "{filter}: a noncreature artifact"
        );
        assert_eq!(
            named(&s, "Plains").len(),
            2,
            "{filter}: a nonland-creature land"
        );
    }
}

// No shared type: not one selector, named.
#[test]
fn alternatives_without_a_shared_type_stay_blocked() {
    let b = forge_test_blockers(&wreck("Creature.Artifact,Land.Enchantment"));
    assert!(b.iter().any(|b| b.contains("filter:alternatives")), "{b:?}");
}

fn lens() -> String {
    card(
        "Test Lens",
        "2",
        "Artifact",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Artifact | Description$ Text.",
    )
}
fn forge_ally() -> String {
    card(
        "Test Forgemaster",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl | AddPower$ 2 | Description$ Text.",
    )
}
fn tagger() -> String {
    card(
        "Test Tagger",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.Artifact+YouCtrl | AddType$ Wizard | Description$ Text.",
    )
}

// CR 613.1d, 613.1g (2026-11-06): type-changing effects apply in layer 4, before power
// changes in layer 7: a creature an effect makes an artifact starts to match "artifact
// creatures you control" and so gets the bonus; without that effect it does not.
#[test]
fn an_effect_that_makes_a_creature_an_artifact_makes_it_match() {
    let mut sc = scenario(&[lens(), forge_ally(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Test Forgemaster", "Test Grizzly"]);
    let s = Script::new(sc.build());
    let bear_id = named(&s, "Test Grizzly")[0];
    assert_eq!(chars(&s.st, bear_id).power, Some(2));

    let mut sc = scenario(&[lens(), forge_ally(), bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Forgemaster", "Test Grizzly", "Test Lens"],
    );
    let s = Script::new(sc.build());
    let bear_id = named(&s, "Test Grizzly")[0];
    assert_eq!(chars(&s.st, bear_id).power, Some(4));
}

// CR 613.8a (2026-11-06): an effect that adds a subtype to "artifact creatures" depends on
// the effect that makes creatures artifacts (applying the second changes what the first
// applies to), so it applies after it whatever their timestamps: the Lens entering last
// (the later timestamp) does not matter.
#[test]
fn the_effect_that_reads_the_type_waits_for_the_one_that_changes_it() {
    let mut sc = scenario(&[lens(), tagger(), bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Tagger", "Test Grizzly", "Test Lens"],
    );
    let s = Script::new(sc.build());
    let bear_id = named(&s, "Test Grizzly")[0];
    assert!(chars(&s.st, bear_id).has_subtype("Wizard"));

    let mut sc = scenario(&[lens(), tagger(), bear()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Lens", "Test Grizzly", "Test Tagger"],
    );
    let s = Script::new(sc.build());
    let bear_id = named(&s, "Test Grizzly")[0];
    assert!(chars(&s.st, bear_id).has_subtype("Wizard"));
}

// The text of a card that asks for two types reads like the printed card.
#[test]
fn the_text_of_artifact_creatures() {
    // Whichever type the filter names first, the printed card says "artifact creatures".
    for (filter, words) in [
        ("Creature.Artifact", "artifact creatures"),
        ("Artifact.Creature", "artifact creatures"),
        (
            "Creature.Artifact,Creature.Land",
            "artifact or land creatures",
        ),
    ] {
        let cat = forge_test_catalog(&[&wreck(filter)], &[]);
        let id = cat.find("Test Wreck").unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ");
        assert!(text.contains(words), "{filter}: {text}");
    }
}

// A filter on spells and in costs is not built for two types: named, not guessed.
#[test]
fn a_spell_filter_with_two_types_stays_blocked() {
    let c = card(
        "Test Hush",
        "U",
        "Instant",
        "A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card.Artifact+Creature | SpellDescription$ Text.",
    );
    assert!(!forge_test_blockers(&c).is_empty());
}
