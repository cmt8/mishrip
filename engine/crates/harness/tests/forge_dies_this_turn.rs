//! D-255. Synthetic cases for a replacement about a specific target.
//! See docs/rules-notes/d255-dies-this-turn.md.

use card_model::{CounterKind, describe::rules_text};
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MARK: &str = "Name:Test Scorch\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 3 | ReplaceDyingDefined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
const SMALL: &str = "Name:Test Finch\nManaCost:1\nTypes:Creature Bird\nPT:2/2\n\
    T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const KILL: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &[]),
        255,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn lethal_damage_replaces_the_graveyard_move_and_precludes_dies() {
    let mut sc = setup(&[SMALL, MARK]);
    let spell = sc.card(A, Zone::Hand, "Test Scorch");
    let id = sc.card(B, Zone::Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    assert_eq!(
        rules_text(s.st.card_def(spell)),
        [
            "This spell deals 3 damage to target creature. If it would die this turn, exile it instead."
        ]
    );
    s.cast("Test Scorch").target_object(id).pass_all();
    assert!(s.find(B, Zone::Exile, "Test Finch").is_some());
    assert!(s.find(A, Zone::Graveyard, "Test Scorch").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 20);
}

#[test]
fn a_walker_can_be_the_target_and_lose_all_loyalty() {
    let walker = "Name:Test Wild Sage\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
        A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let spell = MARK.replace("ValidTgts$ Creature", "ValidTgts$ Creature,Planeswalker");
    let mut sc = setup(&[walker, &spell]);
    sc.card(A, Zone::Hand, "Test Scorch");
    let id = sc.card(B, Zone::Battlefield, "Test Wild Sage");
    sc.counters(id, CounterKind::LOYALTY, 3);
    let mut s = Script::new(sc.build());
    s.cast("Test Scorch").target_object(id).pass_all();
    assert!(s.find(B, Zone::Exile, "Test Wild Sage").is_some());
}

#[test]
fn zero_toughness_exiles_even_an_indestructible_creature() {
    let weak = "Name:Test Miasma\nManaCost:0\nTypes:Instant\n\
        A:SP$ Pump | ValidTgts$ Creature | NumAtt$ -2 | NumDef$ -2 | ReplaceDyingDefined$ Targeted | SpellDescription$ Text.\nOracle:Text.";
    let durable = SMALL.replace("PT:2/2", "PT:2/2\nK:Indestructible");
    let mut sc = setup(&[&durable, weak]);
    sc.card(A, Zone::Hand, "Test Miasma");
    let id = sc.card(B, Zone::Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Miasma").target_object(id).pass_all();
    assert!(s.find(B, Zone::Exile, "Test Finch").is_some());
}

#[test]
fn a_shield_stops_the_damage_and_the_replacement_expires_at_cleanup() {
    for later in [false, true] {
        let mut sc = setup(&[SMALL, MARK, KILL]);
        sc.turn(A, Step::End);
        sc.cards(A, Zone::Hand, &["Test Scorch", "Test Fall"]);
        let id = sc.card(B, Zone::Battlefield, "Test Finch");
        sc.counters(id, CounterKind::SHIELD, 1);
        let mut s = Script::new(sc.build());
        s.cast("Test Scorch").target_object(id).pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::DamageDealt { .. })), 0);
        if later {
            s.pass_all();
            assert_eq!(s.st.turn.active, B);
            s.pass();
        }
        s.cast("Test Fall").target_object(id).pass_all();
        if later {
            assert!(s.find(B, Zone::Graveyard, "Test Finch").is_some());
            s.pass_all();
            assert_eq!(s.st.player(B).life, 22);
        } else {
            assert!(s.find(B, Zone::Exile, "Test Finch").is_some());
        }
    }
}

#[test]
fn a_returning_permanent_is_a_different_object() {
    let flicker = "Name:Test Flicker\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
        SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
        SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
    let big = SMALL.replace("PT:2/2", "PT:2/4");
    let mut sc = setup(&[&big, MARK, KILL, flicker]);
    sc.cards(A, Zone::Hand, &["Test Scorch", "Test Flicker", "Test Fall"]);
    let id = sc.card(B, Zone::Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Scorch").target_object(id).pass_all();
    s.cast("Test Flicker").target_object(id).pass_all();
    let back = s.find(B, Zone::Battlefield, "Test Finch").unwrap();
    assert_ne!(id, back);
    s.cast("Test Fall").target_object(back).pass_all();
    assert!(s.find(B, Zone::Graveyard, "Test Finch").is_some());
}

#[test]
fn only_the_second_fighter_is_exiled() {
    let duel = "Name:Test Border Clash\nManaCost:0\nTypes:Instant\n\
        A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Duel | SpellDescription$ Text.\n\
        SVar:Duel:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.OppCtrl | ReplaceDyingDefined$ ThisTargetedCard\nOracle:Target creature you control fights target creature an opponent controls.";
    let mut sc = setup(&[SMALL, duel]);
    sc.card(A, Zone::Hand, "Test Border Clash");
    let first = sc.card(A, Zone::Battlefield, "Test Finch");
    let second = sc.card(B, Zone::Battlefield, "Test Finch");
    let mut s = Script::new(sc.build());
    s.cast("Test Border Clash")
        .target_object(first)
        .target_object(second)
        .pass_all();
    assert!(s.find(A, Zone::Graveyard, "Test Finch").is_some());
    assert!(s.find(B, Zone::Exile, "Test Finch").is_some());
}

#[test]
fn reject_other_destinations_damage_dependent_and_ambiguous_subjects() {
    for bad in [
        MARK.replace(
            "Defined$ Targeted",
            "Defined$ Targeted | ReplaceDyingZone$ Hand",
        ),
        MARK.replace("Defined$ Targeted", "Defined$ Remembered"),
        MARK.replace("ValidTgts$ Creature", "ValidTgts$ Any"),
        MARK.replace(
            "ValidTgts$ Creature",
            "ValidTgts$ Creature | TargetMin$ 2 | TargetMax$ 2",
        ),
        MARK.replace("ValidTgts$ Creature", "ValidTgts$ Creature,Planeswalker")
            .replace("Defined$ Targeted", "Defined$ ThisTargetedCard.Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
