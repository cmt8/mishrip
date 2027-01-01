//! D-2565. Check the spell on the stack and its actual casting zone.
use card_model::{ManaType::Blue, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE:&str="Name:Test Ink Student
ManaCost:2
Types:Creature Human
PT:2/3
S:Mode$ ReduceCost | ValidCard$ Instant,Sorcery | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.
T:Mode$ SpellCast | ValidCard$ Instant.cmcGE5+wasCastFromYourHandByYou,Sorcery.cmcGE5+wasCastFromYourHandByYou | ValidActivatingPlayer$ You | Execute$ Ready | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Ready:DB$ AlterAttribute | Attributes$ Prepared
AlternateMode:Prepare
Oracle:Text.

ALTERNATE

Name:Test Ink Study
ManaCost:5
Types:Sorcery
A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.
Oracle:Text.";
const GIFT: &str = "Name:Test Ink Gift\nManaCost:5\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PAINT: &str = "Name:Test Ink Spiral\nManaCost:X U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const STOP: &str = "Name:Test Ink Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Ink Copy\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const OTHER: &str = "Name:Test Ink Raven\nManaCost:5\nTypes:Creature Bird\nPT:3/3\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SOURCE, GIFT, PAINT, STOP, COPY, OTHER], &[]),
        2565,
    );
    let src = sc.card(A, Battlefield, "Test Ink Student");
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
        sc.st.players[p.index()].mana_pool.add(Blue, 12);
    }
    (sc, src)
}
fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..}if *source==id))
}
#[test]
fn chosen_x_counts_once_and_cost_reduction_changes_only_the_payment() {
    for x in [3, 4] {
        let (mut sc, src) = scene();
        sc.card(A, Hand, "Test Ink Spiral");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(
            text.contains("mana value 5 or greater") && text.contains("from your hand"),
            "{text}"
        );
        s.cast("Test Ink Spiral").x(x).pay();
        assert_eq!(s.st.player(A).mana_pool.total(), 12 - x);
        let trigger = usize::from(x == 4);
        assert_eq!(hits(&s, src), trigger);
        assert_eq!(s.st.stack.len(), 1 + trigger);
        s.pass_all();
        assert_eq!(s.st.prepared.contains_key(&src), x == 4);
    }
}

#[test]
fn preparation_survives_countering_and_casting_the_exiled_copy_does_not_retrigger() {
    let (mut sc, src) = scene();
    sc.cards(A, Hand, &["Test Ink Gift", "Test Ink Stop"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Ink Gift").pay();
    assert_eq!(s.st.player(A).mana_pool.total(), 8);
    assert_eq!(s.st.stack.len(), 2);
    let spell = s.st.stack[0].id;
    s.cast("Test Ink Stop")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.find(A, Graveyard, "Test Ink Gift").is_some());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pass_all();
        let copy = game.st.prepared[&src].unwrap();
        assert_eq!(game.name(copy), "Test Ink Study");
        game.cast("Test Ink Study").pay();
        assert!(!game.st.prepared.contains_key(&src));
        assert_eq!(game.st.stack.len(), 1);
        game.pass_all();
        assert_eq!(game.st.player(A).life, 22);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn flashback_a_copy_another_caster_and_a_creature_do_not_qualify() {
    let (mut sc, src) = scene();
    sc.card(A, Graveyard, "Test Ink Gift");
    sc.cards(A, Hand, &["Test Ink Copy", "Test Ink Raven"]);
    sc.card(B, Hand, "Test Ink Gift");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ink Gift").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Ink Copy")
        .target_object(spell)
        .pay()
        .pass_all()
        .pass_all()
        .pass_all();
    s.cast("Test Ink Raven").pay().pass_all();
    s.pass().cast("Test Ink Gift").pay().pass_all();
    assert_eq!(hits(&s, src), 0);
    assert!(s.st.prepared.is_empty());
    assert_eq!(s.st.player(A).life, 22);
    assert_eq!(s.st.player(B).life, 21);
}
#[test]
fn reject_unknown_values_mixed_origins_and_copies_without_casts() {
    for bad in [
        SOURCE.replace("cmcGE5", "cmcGEN"),
        SOURCE.replace("cmcGE5", "cmcLT0"),
        SOURCE.replace(
            "Sorcery.cmcGE5+wasCastFromYourHandByYou",
            "Sorcery.cmcGE5+wasCastFromYourGraveyardByYou",
        ),
        SOURCE.replace("Mode$ SpellCast", "Mode$ SpellCastOrCopy"),
        SOURCE.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
