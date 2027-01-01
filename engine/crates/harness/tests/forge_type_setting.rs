//! D-119 part 3: "becomes a [creature type] … and loses all other creature types" (Forge
//! `RemoveCreatureTypes$` on `Animate` and on continuous statics), layer 4. Invented cards in
//! Forge's script format, compiled the way real ones are, then played. Rules text:
//! docs/rules-notes/d119-type-setting.md.

use card_model::CardType;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{GameConfig, ObjectId, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

/// "Until end of turn, target creature loses all abilities and becomes a blue Frog with base
/// power and toughness 1/1."
fn frog_spell() -> String {
    card(
        "Test Frog Hex",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | Power$ 1 | Toughness$ 1 | Types$ Frog | RemoveCreatureTypes$ True | Colors$ Blue | OverwriteColors$ True | RemoveAllAbilities$ True | SpellDescription$ Text.",
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 5);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 6]);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty: {:?}", s.decision());
}

fn subtypes(s: &Script, id: ObjectId) -> Vec<String> {
    let mut v = chars(&s.st, id).subtypes;
    v.sort();
    v
}

fn has_subtype(s: &Script, id: ObjectId, t: &str) -> bool {
    chars(&s.st, id).has_subtype(t)
}

// CR 205.1a, 205.1b (2026-11-06): setting creature types replaces the creature types only —
// an artifact type stays, and so do the card types.
#[test]
fn becomes_a_frog_and_loses_all_other_creature_types() {
    let hex = frog_spell();
    let walker = card(
        "Test Gear Walker",
        "2",
        "Artifact Creature Elf Warrior Vehicle",
        "PT:3/3\nK:Flying",
    );
    let mut sc = scenario(&[&hex, &walker]);
    sc.cards(P0, Zone::Hand, &["Test Frog Hex"]);
    let w = sc.card(P1, Zone::Battlefield, "Test Gear Walker");
    let mut s = Script::new(sc.build());
    s.cast("Test Frog Hex").target_object(w).pay();
    settle(&mut s);
    assert_eq!(subtypes(&s, w), ["Frog", "Vehicle"]);
    let c = chars(&s.st, w);
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    assert!(!c.has(card_model::Keyword::Flying));
    // Until end of turn.
    let turn = s.st.turn.turn_number;
    while s.st.turn.turn_number == turn {
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    assert_eq!(subtypes(&s, w), ["Elf", "Vehicle", "Warrior"]);
}

// CR 702.73a, 613.3: changeling is a characteristic-defining ability applied first in layer
// 4; setting the creature types afterwards replaces "every creature type" as well.
#[test]
fn a_changeling_becomes_only_a_frog() {
    let hex = frog_spell();
    let shifter = card(
        "Test Many-Faced Imp",
        "2",
        "Creature Shapeshifter",
        "PT:2/2\nK:Changeling",
    );
    let mut sc = scenario(&[&hex, &shifter]);
    sc.cards(P0, Zone::Hand, &["Test Frog Hex"]);
    let id = sc.card(P1, Zone::Battlefield, "Test Many-Faced Imp");
    let mut s = Script::new(sc.build());
    assert!(has_subtype(&s, id, "Goblin"));
    s.cast("Test Frog Hex").target_object(id).pay();
    settle(&mut s);
    assert!(has_subtype(&s, id, "Frog"));
    assert!(
        !has_subtype(&s, id, "Goblin"),
        "no longer every creature type"
    );
}

// CR 205.1b: "becomes a 2/2 Assembly-Worker artifact creature until end of turn. It's still a
// land." — card types added, creature types set.
#[test]
fn a_land_becomes_an_artifact_creature_and_is_still_a_land() {
    let factory = card(
        "Test Worker Works",
        "no cost",
        "Land",
        "A:AB$ Animate | Cost$ 1 | Defined$ Self | Power$ 2 | Toughness$ 2 | Types$ Artifact,Creature,Assembly-Worker | RemoveCreatureTypes$ True | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[&factory]);
    let id = sc.card(P0, Zone::Battlefield, "Test Worker Works");
    let mut s = Script::new(sc.build());
    s.activate("Test Worker Works").pay();
    settle(&mut s);
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Land) && c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert_eq!(subtypes(&s, id), ["Assembly-Worker"]);
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
}

// "Target creature loses all creature types until end of turn" alone.
#[test]
fn loses_all_creature_types() {
    let strip = card(
        "Test Nameless Rite",
        "G",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | RemoveCreatureTypes$ True | SpellDescription$ Text.",
    );
    let elf = card("Test Wood Elf", "G", "Creature Elf Druid", "PT:1/1");
    let ef = elf_forge();
    let mut sc = scenario(&[&strip, &elf, &ef]);
    sc.cards(P0, Zone::Hand, &["Test Nameless Rite"]);
    sc.cards(P0, Zone::Battlefield, &["Test Elf Forge"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let mut s = Script::new(sc.build());
    assert!(chars(&s.st, id).is(CardType::Artifact));
    s.cast("Test Nameless Rite").target_object(id).pay();
    settle(&mut s);
    assert!(subtypes(&s, id).is_empty());
    assert!(chars(&s.st, id).is(CardType::Creature));
    // CR 613.8a: the earlier "Elves you control are artifacts" depends on it and waits.
    assert!(!chars(&s.st, id).is(CardType::Artifact), "no longer an Elf");
}

/// "Elves you control are artifacts in addition to their other types."
fn elf_forge() -> String {
    card(
        "Test Elf Forge",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddType$ Artifact | Description$ Text.",
    )
}

/// "Frogs you control are artifacts in addition to their other types."
fn frog_forge() -> String {
    card(
        "Test Frog Forge",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.Frog+YouCtrl | AddType$ Artifact | Description$ Text.",
    )
}

// CR 613.8a, 613.8b: a static "Elves you control are artifacts" with the earlier timestamp
// depends on the later "becomes a Frog and loses all other creature types" (applying that
// changes what the static applies to), so it waits: the Frog is no longer an Elf and isn't an
// artifact. A static "Frogs you control are artifacts" waits the same way and reaches it.
#[test]
fn a_type_setting_effect_and_a_static_by_type_depend() {
    let hex = frog_spell();
    let elf = card("Test Wood Elf", "G", "Creature Elf Druid", "PT:1/1");
    let (ef, ff) = (elf_forge(), frog_forge());
    let mut sc = scenario(&[&hex, &elf, &ef, &ff]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Elf Forge", "Test Frog Forge"],
    );
    sc.cards(P0, Zone::Hand, &["Test Frog Hex"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let mut s = Script::new(sc.build());
    assert!(
        chars(&s.st, id).is(CardType::Artifact),
        "an Elf: an artifact"
    );
    s.cast("Test Frog Hex").target_object(id).pay();
    settle(&mut s);
    let c = chars(&s.st, id);
    assert_eq!(subtypes(&s, id), ["Frog"]);
    assert!(
        c.is(CardType::Artifact),
        "a Frog: the Frog Forge's effect applies after the change"
    );
    // Without the Frog Forge, the Elf Forge alone no longer makes it an artifact.
    let mut sc = scenario(&[&hex, &elf, &ef]);
    sc.cards(P0, Zone::Battlefield, &["Test Elf Forge"]);
    sc.cards(P0, Zone::Hand, &["Test Frog Hex"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Frog Hex").target_object(id).pay();
    settle(&mut s);
    assert!(
        !chars(&s.st, id).is(CardType::Artifact),
        "not an Elf any more: the Elf Forge's effect waited and no longer applies"
    );
}

// The other order of timestamps: the static arrives after the creature became a Frog.
#[test]
fn a_static_that_arrives_later_sees_the_frog() {
    let hex = frog_spell();
    let elf = card("Test Wood Elf", "G", "Creature Elf Druid", "PT:1/1");
    let (ef, ff) = (elf_forge(), frog_forge());
    let mut sc = scenario(&[&hex, &elf, &ef, &ff]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Frog Hex", "Test Elf Forge", "Test Frog Forge"],
    );
    let id = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Frog Hex").target_object(id).pay();
    settle(&mut s);
    s.cast("Test Elf Forge").pay();
    settle(&mut s);
    assert!(!chars(&s.st, id).is(CardType::Artifact), "not an Elf");
    s.cast("Test Frog Forge").pay();
    settle(&mut s);
    assert!(chars(&s.st, id).is(CardType::Artifact), "a Frog");
}

// A static ability that sets creature types: "Enchanted creature is a Demon Spirit."
#[test]
fn enchanted_creature_is_a_demon_spirit() {
    let aura = card(
        "Test Oni Grip",
        "G",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddType$ Demon & Spirit | RemoveCreatureTypes$ True | Description$ Text.",
    );
    let elf = card("Test Wood Elf", "G", "Creature Elf Druid", "PT:1/1");
    let mut sc = scenario(&[&aura, &elf]);
    sc.cards(P0, Zone::Hand, &["Test Oni Grip"]);
    let id = sc.card(P0, Zone::Battlefield, "Test Wood Elf");
    let mut s = Script::new(sc.build());
    s.cast("Test Oni Grip").target_object(id).pay();
    settle(&mut s);
    assert_eq!(subtypes(&s, id), ["Demon", "Spirit"]);
}

#[test]
fn the_text_says_it_loses_the_other_creature_types() {
    let hex = frog_spell();
    let cat = forge_test_catalog(&[&hex], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Frog Hex").unwrap()));
    assert_eq!(
        text,
        [
            "Target creature is also Frog, is blue, loses all abilities, has base power and toughness 1/1 and loses all other creature types until end of turn."
        ]
    );
}

// CR 205.1a: D-155 now replaces card types. A malformed flag or
// a contradictory land-type change remains blocked.
#[test]
fn setting_card_types_is_distinct_from_land_types() {
    let blocked = |extra: &str| {
        forge_test_blockers(&card(
            "Test Odd Hex",
            "G",
            "Instant",
            &format!(
                "A:SP$ Animate | ValidTgts$ Permanent | Types$ Creature,Frog | RemoveCreatureTypes$ True | {extra} | SpellDescription$ Text."
            ),
        ))
    };
    assert!(blocked("RemoveCardTypes$ True").is_empty());
    assert!(!blocked("RemoveCardTypes$ False").is_empty());
    assert!(
        blocked("RemoveLandTypes$ True")
            .iter()
            .any(|b| b == "param:Animate.RemoveLandTypes")
    );
}
