//! D-2292. See docs/rules-notes/d2292-counter-into-play.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::controller_of, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const DENIAL: &str = "Name:Test Canyon Ambush\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | ConditionCheckSVar$ Fits | ConditionSVarCompare$ EQ0 | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ Counter | ConditionCheckSVar$ Fits | ConditionSVarCompare$ GE1 | Defined$ Targeted | Destination$ Battlefield\n\
SVar:Fits:Targeted$Valid Artifact,Creature\nOracle:Put the affected card onto the battlefield under your control.";
const DENY: &str = "Test Canyon Ambush";
const FOX: &str = "Test Canyon Kit";
const KIT: &str = "Name:Test Canyon Kit\nManaCost:0\nTypes:Creature Fox\nPT:1/2\nK:etbCounter:P1P1:2\nOracle:Text.";
const ROCK: &str = "Name:Test Canyon Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const SAFE: &str = "Name:Test Canyon Veil\nManaCost:0\nTypes:Artifact Creature Cat\nPT:1/1\n\
R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:Text.";
const MIRROR: &str = "Name:Test Canyon Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Creature.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target creature spell you control.";
const SKY: &str = "Name:Test Canyon Sky\nManaCost:0\nTypes:Enchantment\nOracle:";
const LIGHT: &str = "Name:Test Canyon Sun\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MORPH: &str =
    "Name:Test Canyon Mole\nManaCost:1\nTypes:Creature Mole\nPT:4/3\nK:Morph:1\nOracle:Morph {1}";
const KICK: &str = "Name:Test Canyon Elk\nManaCost:G\nTypes:Creature Elk\nPT:1/2\nK:Kicker:G\n\
K:etbCounter:P1P1:2:CheckSVar$ Paid:Text.\nSVar:Paid:Count$Kicked.1.0\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const OAK: &str = "Name:Test Canyon Oak\nManaCost:X G\nTypes:Creature Treefolk\nPT:1/2\nK:etbCounter:P1P1:X\nSVar:X:Count$xPaid\nOracle:Text.";

fn scene(name: &str) -> Script {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                DENIAL, KIT, ROCK, SAFE, MIRROR, SKY, LIGHT, OAK, MORPH, KICK,
            ],
            &[],
        ),
        2292,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest"]);
    sc.card(A, Hand, name);
    sc.card(A, Hand, "Test Canyon Echo");
    let counter = sc.card(B, Hand, DENY);
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(counter)).join(" ");
    assert!(
        text.contains("counter target spell") || text.contains("Counter target spell"),
        "{text}"
    );
    assert!(
        text.contains("an artifact or creature spell")
            && text.contains("under your control instead"),
        "{text}"
    );
    s
}
fn events(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Countered{object} if *object==id))
}

#[test]
fn qualifying_card_changes_zones_once_and_undergoes_entry_replacements() {
    for name in [FOX, "Test Canyon Stone"] {
        let mut s = scene(name);
        s.cast(name);
        let spell = s.st.stack[0].id;
        s.pass().cast(DENY).target_object(spell);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.pass_all();
            assert!(game.st.stack.is_empty());
            assert_eq!(events(game, spell), 1);
            assert_eq!(game.count(|e|matches!(e,Event::ZoneChange{old,from:Stack,to:Battlefield,..} if *old==spell)),1);
            let entered = game.find(A, Battlefield, name).unwrap();
            assert_eq!(controller_of(&game.st, entered), B);
            assert!(game.st.object(entered).arrived.cast.is_none());
            assert_eq!(
                game.st.object(entered).counters_of(CounterKind::PlusOne),
                if name == FOX { 2 } else { 0 }
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn other_spells_are_countered_normally() {
    for name in ["Test Canyon Sun", "Test Canyon Sky"] {
        let mut s = scene(name);
        s.cast(name);
        let spell = s.st.stack[0].id;
        s.pass().cast(DENY).target_object(spell).pass_all();
        assert_eq!(events(&s, spell), 1);
        assert!(s.find(A, Graveyard, name).is_some());
        assert_eq!(s.st.player(A).life, 20);
    }
}

#[test]
fn an_uncounterable_artifact_creature_resolves_for_its_caster() {
    let name = "Test Canyon Veil";
    let mut s = scene(name);
    s.cast(name);
    let spell = s.st.stack[0].id;
    s.pass().cast(DENY).target_object(spell).pass_all();
    assert_eq!(events(&s, spell), 0);
    assert_eq!(s.st.stack[0].id, spell);
    s.pass_all();
    let entered = s.find(A, Battlefield, name).unwrap();
    assert_eq!(controller_of(&s.st, entered), A);
    assert_eq!(s.st.object(entered).arrived.cast.unwrap().by, A);
}

#[test]
fn a_countered_copy_never_becomes_a_token() {
    let mut s = scene(FOX);
    s.cast(FOX);
    let real = s.st.stack[0].id;
    s.cast("Test Canyon Echo").target_object(real).pass_all();
    let copy = s.st.stack[1].id;
    assert!(s.st.object(copy).spell_copy);
    s.pass().cast(DENY).target_object(copy).pass_all();
    assert_eq!(events(&s, copy), 1);
    assert_eq!(s.st.stack[0].id, real);
    assert_eq!(s.st.zones.battlefield.len(), 3);
    s.pass_all();
    let entered = s.find(A, Battlefield, FOX).unwrap();
    assert_eq!(controller_of(&s.st, entered), A);
    assert_eq!(s.st.zones.battlefield.len(), 4);
}

#[test]
fn chosen_x_and_spent_mana_belong_to_the_countered_spell() {
    let name = "Test Canyon Oak";
    let mut s = scene(name);
    s.cast(name).x(2).pay();
    let spell = s.st.stack[0].id;
    assert_eq!(s.st.stack[0].x, 2);
    assert_eq!(s.st.object(spell).spent_to_cast.total(), 3);
    s.pass().cast(DENY).target_object(spell).pass_all();
    let entered = s.find(A, Battlefield, name).unwrap();
    assert_eq!(s.st.object(entered).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(s.st.object(entered).spent_to_cast.total(), 0);
    assert!(s.st.object(entered).arrived.cast.is_none());
    assert_eq!(s.st.player(A).cast_this_turn.len(), 1);
    assert_eq!(controller_of(&s.st, entered), B);
}

#[test]
fn a_countered_kicked_spell_carries_no_payment_or_entry_trigger() {
    let name = "Test Canyon Elk";
    let mut s = scene(name);
    s.cast(name)
        .pick("kick", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay();
    let spell = s.st.stack[0].id;
    assert_eq!(
        s.st.stack[0].optional,
        Some(card_model::OptionalCostKind::Kicker)
    );
    s.pass().cast(DENY).target_object(spell).pass_all();
    let entered = s.find(A, Battlefield, name).unwrap();
    assert!(s.st.object(entered).kicked_with.is_none());
    assert_eq!(s.st.object(entered).counters_of(CounterKind::PlusOne), 0);
    assert!(s.st.stack.is_empty());
}

#[test]
fn the_face_down_card_stays_face_down() {
    let name = "Test Canyon Mole";
    let mut s = scene(name);
    s.pick("face down", |_, o| {
        matches!(o, OptionDesc::CastFaceDown { .. })
    })
    .pay();
    let spell = s.st.stack[0].id;
    assert!(s.st.object(spell).face_down.is_some());
    let instance = s.st.object(spell).card_instance;
    s.pass().cast(DENY).target_object(spell).pass_all();
    let entered = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).card_instance == instance)
        .unwrap();
    assert!(s.st.object(entered).face_down.is_some());
    assert!(s.st.object(entered).arrived.cast.is_none());
    assert_eq!(controller_of(&s.st, entered), B);
}

#[test]
fn require_complementary_conditions_on_a_single_spell_target() {
    assert!(forge_test_blockers(DENIAL).is_empty());
    for types in ["Artifact", "Creature", "Creature,Artifact"] {
        assert!(forge_test_blockers(&DENIAL.replace("Artifact,Creature", types)).is_empty());
    }
    for (was, now) in [
        ("TargetType$ Spell", "TargetType$ Activated,Triggered"),
        ("GE1", "GE2"),
        ("EQ0", "GT0"),
        ("Artifact,Creature", "Instant"),
        ("Defined$ Targeted", "Defined$ Self"),
        (
            "Destination$ Battlefield",
            "Destination$ Battlefield | Tapped$ True",
        ),
        (
            "DB$ Counter | ConditionCheckSVar$ Fits",
            "DB$ Counter | ConditionCheckSVar$ Other",
        ),
    ] {
        assert!(
            !forge_test_blockers(&DENIAL.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
