//! D-624. APNAP type choices and a shared return from graveyards.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RALLY: &str = "Name:Test Midnight Muster
ManaCost:0
Types:Instant
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ NameType | SubAbility$ BringBack | SpellDescription$ Text.
SVar:NameType:DB$ ChooseType | Type$ Creature | Defined$ Player.IsRemembered | SubAbility$ Track
SVar:Track:DB$ PumpAll | ValidCards$ Creature.ChosenType | PumpZone$ Graveyard | RememberPumped$ True
SVar:BringBack:DB$ ChangeZoneAll | Origin$ Graveyard | ChangeType$ Creature.IsRemembered | Destination$ Battlefield | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Each player chooses a creature type. Each player returns all creature cards of a type chosen this way from their graveyard to the battlefield.";
const WOLF: &str = "Name:Test Ember Wolf\nManaCost:R\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const MAGE: &str = "Name:Test Dusk Mage\nManaCost:1 U\nTypes:Creature Elf Wizard\nPT:1/2\nOracle:";
const OWL: &str = "Name:Test Cloud Owl\nManaCost:2 U\nTypes:Creature Bird\nPT:1/3\nOracle:";
const CHANGELING: &str = "Name:Test Cloud Mimic\nManaCost:G\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const WATCH: &str = "Name:Test Dusk Shepherd\nManaCost:2 G\nTypes:Creature Elf\nPT:1/1\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife | LifeAmount$ 1 | Defined$ You\nOracle:Whenever another creature you control enters, you gain 1 life.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RALLY, WOLF, MAGE, OWL, CHANGELING, WATCH], &[]),
        624,
    );
    sc.turn(B, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(C, Hand, "Test Midnight Muster");
    sc
}
fn cast(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Midnight Muster").pass_all();
    s
}
fn choose(s: &mut Script, player: PlayerId, ty: &str) {
    assert_eq!(s.who(), player);
    assert!(matches!(s.kind(), ChoiceKind::Choose { ability: None, .. }));
    s.pick(
        "type",
        |_, o| matches!(o, OptionDesc::CreatureType{name} if name.name()==ty),
    );
}
#[test]
fn choices_are_public_from_the_active_player_and_apply_to_every_graveyard() {
    let mut sc = scene();
    sc.cards(
        A,
        Graveyard,
        &["Test Ember Wolf", "Test Dusk Mage", "Test Cloud Owl"],
    );
    sc.cards(B, Graveyard, &["Test Cloud Mimic", "Forest"]);
    sc.card(C, Graveyard, "Test Ember Wolf");
    let mut s = cast(sc);
    choose(&mut s, B, "Wizard");
    assert_eq!(s.count(|e| matches!(e, Event::Chose { player: B, .. })), 1);
    assert!(s.st.zones.battlefield.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, C, "Elf");
        assert!(g.st.zones.battlefield.is_empty());
        choose(g, A, "Wolf");
        assert_eq!(g.st.zones.battlefield.len(), 4);
        for (owner, name) in [
            (A, "Test Ember Wolf"),
            (A, "Test Dusk Mage"),
            (B, "Test Cloud Mimic"),
            (C, "Test Ember Wolf"),
        ] {
            let id = g.find(owner, Battlefield, name).unwrap();
            assert_eq!(chars(&g.st, id).controller, owner);
        }
        assert!(g.find(A, Graveyard, "Test Cloud Owl").is_some());
        assert!(g.find(B, Graveyard, "Forest").is_some());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn duplicate_types_are_legal_and_matching_creatures_see_one_another_enter() {
    let mut sc = scene();
    sc.cards(
        C,
        Graveyard,
        &["Test Dusk Mage", "Test Dusk Shepherd", "Test Ember Wolf"],
    );
    let mut s = cast(sc);
    for p in [B, C, A] {
        choose(&mut s, p, "Elf");
    }
    assert_eq!(s.count(|e| matches!(e, Event::Chose { .. })), 3);
    assert_eq!(s.st.zones.battlefield.len(), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.players[C.index()].life, 41);
}
#[test]
fn empty_graveyards_do_not_skip_the_choices() {
    let mut s = cast(scene());
    for p in [B, C, A] {
        choose(&mut s, p, "Dragon");
    }
    assert!(s.st.stack.is_empty());
    assert!(s.st.zones.battlefield.is_empty());
}
#[test]
fn reject_other_players_filters_modifications_zones_and_unbounded_memory() {
    for bad in [
        RALLY.replace("Player.IsRemembered", "You"),
        RALLY.replace("Creature.ChosenType", "Creature.YouCtrl+ChosenType"),
        RALLY.replace("RememberPumped$ True", "RememberPumped$ True | NumAtt$ 2"),
        RALLY.replace("PumpZone$ Graveyard", "PumpZone$ Exile"),
        RALLY.replace("Creature.IsRemembered", "Creature"),
        RALLY.replace(
            "Destination$ Battlefield",
            "Destination$ Battlefield | GainControl$ True",
        ),
        RALLY.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
