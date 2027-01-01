//! D-2601. See docs/rules-notes/d2601-any-permanent-activation.md.
use card_model::{AbilityDef, CardScript, Trigger, Who, describe::rules_text};
use engine_core::{
    GameConfig, PlayerId, mana::ManaType, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
use std::sync::Arc;

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Abbey Clerk";
const WATCH:&str="Name:Test Abbey Clerk
ManaCost:0
Types:Creature Zombie Cleric
PT:1/3
T:Mode$ AbilityCast | ValidActivatingPlayer$ Opponent | ValidSA$ Activated.!ManaAbility | ActivationLimit$ 1 | TriggerZones$ Battlefield | ValidCard$ Permanent.inZoneBattlefield | Execute$ Create | TriggerDescription$ Text.
SVar:Create:DB$ Token | TokenScript$ w_1_1_test_abbey_zombie
Oracle:Text. This ability triggers only once each turn.";
const TOKEN: (&str, &str) = (
    "w_1_1_test_abbey_zombie",
    "Name:Test Abbey Zombie\nManaCost:no cost\nColors:white\nTypes:Creature Zombie\nPT:1/1\nOracle:Text.",
);
const BELL: &str = "Name:Test Abbey Bell\nManaCost:1\nTypes:Enchantment\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CLIFF: &str = "Name:Test Abbey Cliff\nManaCost:no cost\nTypes:Land\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CYCLE: &str =
    "Name:Test Abbey Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nK:Cycling:0\nOracle:Text.";
const STOP: &str = "Name:Test Abbey Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WATCH, BELL, CLIFF, CYCLE, STOP], &[TOKEN]),
        2601,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Battlefield, "Test Abbey Bell");
    }
    sc.card(B, Battlefield, NAME);
    sc.cards(A, Battlefield, &["Test Abbey Cliff", "Forest"]);
    sc.cards(A, Hand, &["Test Abbey Fox", "Test Abbey Quiet"]);
    sc
}

#[test]
fn cycling_and_mana_do_not_consume_the_trigger_and_a_sacrificed_permanent_still_qualifies() {
    let mut s = Script::new(scene().build());
    let watch = s.find(B, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(watch)).join(" ");
    assert!(
        text.contains("an opponent activates a nonmana ability of a permanent")
            && text.contains("once each turn"),
        "{text}"
    );
    s.tap("Forest", ManaType::Green);
    assert!(s.st.stack.is_empty());
    s.activate("Test Abbey Fox").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().activate("Test Abbey Cliff").pay();
    assert!(s.find(A, Graveyard, "Test Abbey Cliff").is_some());
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack.last().unwrap().controller, B);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Battlefield, "Test Abbey Zombie").is_some());
        g.pass_all().activate("Test Abbey Bell").pay();
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn once_across_opponents_even_when_countered_then_reset_each_turn() {
    let mut s = Script::new(scene().build());
    // The observer's controller gets no trigger for their own ability.
    s.pass().activate("Test Abbey Bell").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().activate("Test Abbey Bell").pay();
    assert_eq!(s.st.stack.len(), 2);
    let trigger = s.st.stack.last().unwrap().id;
    s.cast("Test Abbey Quiet")
        .target_object(trigger)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(B, Battlefield, "Test Abbey Zombie").is_none());
    s.pass().pass().activate("Test Abbey Bell").pay();
    assert_eq!(s.who(), C);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    for _ in 0..15 {
        if s.st.turn.active == B {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    s.pass().pass().activate("Test Abbey Cliff").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(B, Battlefield, "Test Abbey Zombie").is_some());
}

#[test]
fn an_empty_legacy_type_filter_still_matches_nothing() {
    let mut sc = scene();
    let catalog = Arc::make_mut(&mut sc.st.catalog);
    let index = catalog.find(NAME).unwrap().0 as usize;
    let card = &mut catalog.defs[index];
    let AbilityDef::Triggered { when, .. } = &mut card.abilities[0] else {
        panic!()
    };
    assert_eq!(*when, Trigger::ActivateAnyPermanent(Who::Opponent));
    *when = Trigger::ActivatePermanent {
        by: Who::Opponent,
        of: Vec::new(),
    };
    let script = CardScript {
        verified: true,
        tests: vec!["legacy".into()],
        card: card.clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    let mut s = Script::new(sc.build());
    s.activate("Test Abbey Bell").pay();
    assert_eq!(s.st.stack.len(), 1);
}

#[test]
fn reject_missing_zone_mana_or_activator_filters() {
    let watch = WATCH.replace(
        "DB$ Token | TokenScript$ w_1_1_test_abbey_zombie",
        "DB$ Draw | Defined$ You | NumCards$ 1",
    );
    assert!(forge_test_blockers(&watch).is_empty());
    for (from, to) in [
        ("Activated.!ManaAbility", "Activated.ManaAbility"),
        ("Activated.!ManaAbility", "Activated"),
        ("Permanent.inZoneBattlefield", "Permanent"),
        ("Permanent.inZoneBattlefield", "Permanent.inZoneHand"),
        (
            "Permanent.inZoneBattlefield",
            "Permanent.inZoneBattlefield+YouCtrl",
        ),
        ("Opponent", "Opponent.Chosen"),
        ("ActivationLimit$ 1", "ActivationLimit$ 2"),
    ] {
        assert!(
            !forge_test_blockers(&watch.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}

#[test]
fn a_permanent_without_a_card_type_still_has_a_nonmana_activation() {
    let mut sc = scene();
    let catalog = Arc::make_mut(&mut sc.st.catalog);
    let bell = catalog.find("Test Abbey Bell").unwrap();
    catalog.defs[bell.0 as usize].card_types.clear();
    let mut s = Script::new(sc.build());
    s.activate("Test Abbey Bell").pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(B, Battlefield, "Test Abbey Zombie").is_some());
}
