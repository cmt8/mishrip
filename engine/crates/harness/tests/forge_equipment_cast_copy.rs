//! D-1828. Copy a cast spell once. Count actual Equipment on the same creature.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Twin Sails";
const SAILS: &str = "Name:Test Twin Sails\nManaCost:0\nTypes:Artifact Equipment\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility\n\
 S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddKeyword$ Double Strike | IsPresent$ Equipment.AttachedTo Creature.EquippedBy | PresentCompare$ GE2 | Description$ Text.\n\
 K:Equip:1\nOracle:Text.";
const MOTH: &str = "Name:Test Sand Moth\nManaCost:1\nTypes:Creature Insect\nPT:2/1\nOracle:Text.";
const STOP: &str = "Name:Test Sink\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const AURA: &str =
    "Name:Test Bubble\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const ANCHOR: &str =
    "Name:Test Anchor\nManaCost:4\nTypes:Artifact Equipment\nK:Equip:2\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SAILS, MOTH, STOP, AURA, ANCHOR], &[]),
        1828,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 4]);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}
fn equip(s: &mut Script, item: ObjectId, host: ObjectId) {
    s.pick(
        "equip",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==item),
    )
    .target_object(host)
    .pay()
    .pass_all();
}
#[test]
fn the_copy_becomes_a_token_without_triggering_again_and_tracks_its_host() {
    let mut sc = scene();
    let left = sc.card(A, Battlefield, "Test Sand Moth");
    let right = sc.card(A, Battlefield, "Test Sand Moth");
    let aura = sc.card(A, Battlefield, "Test Bubble");
    sc.attach(aura, left);
    let spell = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("two or more Equipment are attached to it"),
        "{text}"
    );
    s.cast(NAME);
    assert_eq!(s.st.stack.len(), 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.stack.len(), 2);
        g.pass_all();
        assert_eq!(g.st.stack.len(), 1);
        let first = g.find(A, Battlefield, NAME).unwrap();
        assert!(g.st.object(first).is_token);
        g.pass_all();
        assert!(g.st.stack.is_empty());
        let second = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| id != first && g.name(id) == NAME)
            .unwrap();
        assert!(!g.st.object(second).is_token);
        equip(g, first, left);
        assert!(!chars(&g.st, left).has(Keyword::DoubleStrike));
        equip(g, second, left);
        assert!(chars(&g.st, left).has(Keyword::DoubleStrike));
        equip(g, first, right);
        assert!(!chars(&g.st, left).has(Keyword::DoubleStrike));
        assert!(!chars(&g.st, right).has(Keyword::DoubleStrike));
        equip(g, second, right);
        assert!(chars(&g.st, right).has(Keyword::DoubleStrike));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn last_known_spell_is_copied_after_the_original_was_countered() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Sink");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    let original = s.st.stack[0].id;
    s.pass()
        .cast("Test Sink")
        .target_object(original)
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    assert!(s.st.object(id).is_token);
    assert!(s.st.stack.is_empty());
}
#[test]
fn putting_equipment_directly_onto_the_battlefield_does_not_trigger_and_the_second_can_be_foreign()
{
    let mut sc = scene();
    let host = sc.card(A, Battlefield, "Test Sand Moth");
    for (player, name) in [(A, NAME), (B, "Test Anchor")] {
        let id = sc.card(player, Battlefield, name);
        sc.attach(id, host);
    }
    let s = Script::new(sc.build());
    assert!(s.st.stack.is_empty());
    assert!(chars(&s.st, host).has(Keyword::DoubleStrike));
}
#[test]
fn other_counts_and_unsupported_copy_contexts_remain_blocked() {
    for bad in [
        SAILS.replace(
            "TriggeredSpellAbility",
            "TriggeredSpellAbility | NonLegendary$ True",
        ),
        SAILS.replace("GE2", "LE2"),
        SAILS.replace("GE2", "GE3"),
        SAILS.replace("Creature.EquippedBy", "Creature.EquippedBy+Other"),
        SAILS.replace("Defined$ TriggeredSpellAbility", "Defined$ Parent"),
        SAILS.replace(
            "Mode$ SpellCast",
            "Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn optional_copy_after_a_death_can_change_targets() {
    const CUT: &str = "Name:Test Double Cut\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Echo | CheckSVar$ Died | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
 SVar:Died:Count$Morbid.1.0\nOracle:You may choose new targets for the copy.";
    for (died, copy) in [(false, false), (true, false), (true, true)] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[CUT, MOTH], &[]),
            1828,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Island", 10);
        }
        sc.cards(A, Hand, &["Test Double Cut"; 2]);
        let [one, two, three] = [0, 1, 2].map(|_| sc.card(B, Battlefield, "Test Sand Moth"));
        let mut s = Script::new(sc.build());
        if died {
            s.cast("Test Double Cut").target_object(one).pass_all();
        }
        s.cast("Test Double Cut").target_object(two);
        assert_eq!(s.st.stack.len(), 1 + usize::from(died));
        if died {
            s.pass_all();
            s.pick("copy", |_, o| matches!(o, OptionDesc::Accept) == copy);
            if copy {
                s.target_object(three).pass_all();
            }
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(
            s.st.zones.graveyards[1].len(),
            1 + usize::from(died) + usize::from(copy)
        );
    }
}
