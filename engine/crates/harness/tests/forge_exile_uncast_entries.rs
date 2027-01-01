//! D-1444. See docs/rules-notes/d1444-exile-uncast-entries.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WARD:&str="Name:Test Dune Warden
ManaCost:0
Types:Creature Elf
PT:1/4
K:Flash
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Divert | Description$ Text.
SVar:Divert:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True
Oracle:Flash\\nText.";
const MOTH: &str = "Name:Test Dune Moth\nManaCost:0\nTypes:Creature Insect\nPT:2/2\nOracle:";
const FOX: &str = "Name:Test Dune Fox\nManaCost:0\nTypes:Artifact Creature Fox\nPT:3/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Up | TriggerDescription$ Text.\nSVar:Up:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const RISE: &str = "Name:Test Dune Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Dune Double\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const MAKE: &str = "Name:Test Dune Mist\nManaCost:0\nTypes:Instant\nA:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const SUMMON: &str = "Name:Test Dune Bird\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenAmount$ 1 | TokenScript$ test_dune_lark | SpellDescription$ Text.\nOracle:Text.";
const LARK: &str = "Name:Test Dune Lark\nManaCost:no cost\nTypes:Creature Bird\nPT:2/2\nOracle:";
const BLINK: &str = "Name:Test Dune Trip\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature.YouOwn | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Delay | SpellDescription$ Text.\n\
SVar:Delay:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Return | RememberObjects$ RememberedLKI | SubAbility$ Clear\n\
SVar:Return:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BELL: &str = "Name:Test Dune Bell\nManaCost:0\nTypes:Artifact\nOracle:";
const CLONE: &str = "Name:Test Dune Reflection\nManaCost:2\nTypes:Artifact Creature Shapeshifter\nPT:2/2\nK:ETBReplacement:Copy:Form:Optional\nSVar:Form:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Dune Lens\nManaCost:2\nTypes:Artifact\nK:ETBReplacement:Copy:Form:Optional\nSVar:Form:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const RESTORE: &str = "Name:Test Dune Forge\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Artifact.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const WAKE: &str = "Name:Test Dune Call\nManaCost:1\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact | AddType$ Creature | SetPower$ 1 | SetToughness$ 3 | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WARD, MOTH, FOX, RISE, COPY, MAKE, SUMMON, BLINK, BELL, CLONE, LENS, RESTORE, WAKE,
            ],
            &[("test_dune_lark", LARK)],
        ),
        1444,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn a_simultaneous_source_does_not_apply_but_one_already_present_diverts_both() {
    for existing in [false, true] {
        let mut sc = scene();
        if existing {
            sc.card(B, Battlefield, "Test Dune Warden");
        }
        sc.cards(A, Graveyard, &["Test Dune Warden", "Test Dune Fox"]);
        sc.card(A, Hand, "Test Dune Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Dune Wind").pass_all();
        assert_eq!(s.st.stack.len(), usize::from(!existing));
        if !existing {
            s.pass_all();
        }
        for n in ["Test Dune Warden", "Test Dune Fox"] {
            let zone = if existing { Exile } else { Battlefield };
            assert!(s.find(A, zone, n).is_some());
        }
        assert_eq!(s.st.player(A).life, if existing { 40 } else { 44 });
        assert!(
            s.st.zones.graveyards[0]
                .iter()
                .all(|&id| s.name(id) == "Test Dune Wind")
        );
    }
}
#[test]
fn command_cast_spell_copy_and_created_token_all_enter() {
    let mut sc = scene();
    let w = sc.card(B, Battlefield, "Test Dune Warden");
    sc.commander(A, Command, "Test Dune Moth");
    sc.cards(A, Hand, &["Test Dune Double", "Test Dune Bird"]);
    let mut s = Script::new(sc.build());
    let t = rules_text(s.st.card_def(w)).join(" ");
    assert!(
        t.contains("nontoken creature would enter and it wasn't cast, exile it instead"),
        "{t}"
    );
    s.cast("Test Dune Moth");
    let spell = s.st.stack[0].id;
    s.cast("Test Dune Double")
        .target_object(spell)
        .pass_all()
        .pass_all()
        .pass_all();
    s.cast("Test Dune Bird").pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 4);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).is_token)
            .count(),
        2
    );
    assert!(s.st.zones.exile.is_empty());
}
#[test]
fn a_manifested_land_is_a_would_be_creature_but_exiled_face_up() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dune Warden");
    sc.card(A, Hand, "Test Dune Mist");
    let mut s = Script::new(sc.build());
    s.cast("Test Dune Mist").pass_all();
    let card = s.find(A, Exile, "Forest").unwrap();
    assert!(s.st.object(card).face_down.is_none());
    assert!(chars(&s.st, card).is(CardType::Land));
    assert_eq!(s.st.zones.battlefield.len(), 1);
}
#[test]
fn copy_first_then_check_the_would_be_creature_and_exile_the_actual_card() {
    for (enter, model, exile) in [
        ("Test Dune Reflection", "Test Dune Bell", false),
        ("Test Dune Lens", "Test Dune Fox", true),
    ] {
        let mut sc = scene();
        sc.card(B, Battlefield, "Test Dune Warden");
        let to_copy = sc.card(B, Battlefield, model);
        let id = sc.card(A, Graveyard, enter);
        sc.card(A, Hand, "Test Dune Forge");
        let mut s = Script::new(sc.build());
        s.cast("Test Dune Forge").target_object(id).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("copy", |_, o| *o == OptionDesc::Card { card: to_copy });
            let id = g
                .find(A, if exile { Exile } else { Battlefield }, enter)
                .unwrap();
            assert_eq!(chars(&g.st, id).name, if exile { enter } else { model });
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_continuous_creature_type_counts_on_entry() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Dune Warden");
    sc.card(B, Battlefield, "Test Dune Call");
    let id = sc.card(A, Graveyard, "Test Dune Bell");
    sc.card(A, Hand, "Test Dune Forge");
    let mut s = Script::new(sc.build());
    s.cast("Test Dune Forge").target_object(id).pass_all();
    assert!(s.find(A, Exile, "Test Dune Bell").is_some());
}
#[test]
fn on_reexile_the_new_commander_object_gets_another_choice() {
    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    let commander = sc.commander(A, Battlefield, "Test Dune Moth");
    sc.card(A, Hand, "Test Dune Trip");
    sc.card(B, Hand, "Test Dune Warden");
    let mut s = Script::new(sc.build());
    s.cast("Test Dune Trip").target_object(commander).pass_all();
    s.pick("leave exiled", |_, o| *o == OptionDesc::Decline);
    let first = s.find(A, Exile, "Test Dune Moth").unwrap();
    s.pass().cast("Test Dune Warden").pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let second = s.find(A, Exile, "Test Dune Moth").unwrap();
    assert_ne!(first, second);
    assert_eq!(s.count(|e|matches!(e,Event::ZoneChange{old,new,from:Exile,to:Exile,..} if *old==first&&*new==second)),1);
    s.pick("return to command", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Command, "Test Dune Moth").is_some());
    s.st.check_invariants().unwrap();
}
#[test]
fn reject_changed_destinations_conditions_or_zone_restrictions() {
    for (from, to) in [
        ("Origin$ All", "Origin$ Graveyard"),
        ("Destination$ Exile", "Destination$ Hand"),
        ("Defined$ ReplacedCard", "Defined$ Self"),
        ("!wasCast", "!wasCastByYou"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        ("!token+", ""),
        ("Hidden$ True", "Hidden$ True | Tapped$ True"),
    ] {
        assert!(
            !forge_test_blockers(&WARD.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
