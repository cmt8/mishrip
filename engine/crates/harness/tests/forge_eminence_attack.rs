//! D-2725. See docs/rules-notes/d2725-eminence-attack.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{self, *},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const CAPTAIN: &str = "Test Dale Captain";
const RIDER: &str = "Test Dale Rider";
const SOURCE:&str="Name:Test Dale Captain
ManaCost:2 W
Types:Legendary Creature Fox Knight
PT:2/4
K:First Strike
T:Mode$ AttackersDeclared | ValidAttackers$ Card.Knight+YouCtrl | TriggerZones$ Command | PresentZone$ Command | IsPresent$ Card.StrictlySelf | Execute$ Loot | TriggerDescription$ Text.
T:Mode$ AttackersDeclared | ValidAttackers$ Card.Knight+YouCtrl | TriggerZones$ Battlefield | PresentZone$ Battlefield | IsPresent$ Card.StrictlySelf | Execute$ Loot | Secondary$ True | TriggerDescription$ Text.
SVar:Loot:DB$ Draw | Defined$ You | NumCards$ 1 | SubAbility$ Drop
SVar:Drop:DB$ Discard | Defined$ You | NumCards$ 1 | Mode$ TgtChoose
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | CombatDamage$ True | Execute$ Revive | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Revive:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ChangeNum$ 1 | ValidTgts$ Creature.YouOwn+Knight
Oracle:Whenever your Knights attack, if this card is in the command zone or on the battlefield, draw then discard. Additional effect on combat damage.";
const KNIGHT: &str = "Name:Test Dale Rider\nManaCost:2\nTypes:Creature Knight\nPT:2/2\nOracle:";
const DOG: &str = "Name:Test Dale Dog\nManaCost:1\nTypes:Creature Dog\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Dale Quake\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Dale Horn\nManaCost:3\nTypes:Artifact\nS:Mode$ Panharmonicon | ValidMode$ Attacks,AttackersDeclared,AttackersDeclaredOneTarget | ValidCard$ Permanent.YouCtrl | ValidCause$ Knight | Description$ Text.\nOracle:Text.";

fn setup(zone: Zone) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, KNIGHT, DOG, KILL, ECHO], &[]),
        2725,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, RIDER, 8);
    }
    let chief = sc.commander(A, zone, CAPTAIN);
    sc.card(A, Hand, "Test Dale Quake");
    (sc, chief)
}
fn declare(sc: Scenario, attacks: &[(ObjectId, PlayerId)]) -> Script {
    let mut s = Script::new(sc.build());
    s.pass_all();
    for &(attacker, defender) in attacks {
        // The captain is offered first when on the battlefield.
        if !s
            .options()
            .contains(&OptionDesc::Attack { attacker, defender })
        {
            assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
            s.respond(Response::Pick(vec![]));
        }
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack { attacker, defender }
        });
    }
    if s.kind() == ChoiceKind::DeclareAttackers {
        s.respond(Response::Pick(vec![]));
    }
    s
}
fn discard(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Discard);
    let id = s.find(A, Hand, RIDER).unwrap();
    s.pick("discard what was drawn", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
}

#[test]
fn a_single_draw_for_knights_attacking_two_players_from_either_zone() {
    for zone in [Command, Battlefield] {
        let (mut sc, chief) = setup(zone);
        let riders = sc.cards(A, Battlefield, &[RIDER, RIDER]);
        let mut s = declare(sc, &[(riders[0], B), (riders[1], C)]);
        let text = rules_text(s.st.card_def(chief)).join(" ");
        assert!(
            text.contains("command zone") && text.contains("you attack"),
            "{text}"
        );
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            discard(g);
            assert!(g.st.stack.is_empty());
            assert!(g.find(A, Graveyard, RIDER).is_some());
            g.pass_all().pass_all();
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn own_attack_can_discard_a_creature_for_the_later_damage_trigger() {
    let (sc, chief) = setup(Battlefield);
    let mut s = declare(sc, &[(chief, C)]);
    discard(&mut s);
    let target = s.find(A, Graveyard, RIDER).unwrap();
    s.pass_all().pass_all().target_object(target).pass_all();
    assert!(s.find(A, Battlefield, RIDER).is_some());
    assert_eq!(s.st.player(C).life, 38);
}

#[test]
fn no_trigger_from_hand_a_different_controller_or_an_unmatched_attacker() {
    for (zone, player, card) in [
        (Hand, A, RIDER),
        (Command, B, RIDER),
        (Command, A, "Test Dale Dog"),
    ] {
        let (mut sc, _) = setup(zone);
        sc.turn(player, Step::BeginningOfCombat);
        let attacker = sc.card(player, Battlefield, card);
        let s = declare(sc, &[(attacker, C)]);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn moving_to_command_before_resolution_breaks_identity() {
    let (mut sc, chief) = setup(Battlefield);
    let rider = sc.card(A, Battlefield, RIDER);
    let mut s = declare(sc, &[(rider, B)]);
    s.cast("Test Dale Quake").target_object(chief).pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("command", |_, o| *o == OptionDesc::Accept)
        .pass_all();
    assert_ne!(s.find(A, Command, CAPTAIN).unwrap(), chief);
    assert!(s.find(A, Hand, RIDER).is_none());
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

#[test]
fn only_a_battlefield_source_gets_the_extra_permanent_trigger() {
    for zone in [Command, Battlefield] {
        let (mut sc, _) = setup(zone);
        let rider = sc.card(A, Battlefield, RIDER);
        sc.card(A, Battlefield, "Test Dale Horn");
        let mut s = declare(sc, &[(rider, B)]);
        if zone == Battlefield && s.kind() != ChoiceKind::Priority {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), if zone == Command { 1 } else { 2 });
    }
}

#[test]
fn a_zone_pair_requires_matching_filters_events_and_self_checks() {
    for bad in [
        SOURCE.replacen("Knight+YouCtrl", "Knight+OppCtrl", 1),
        SOURCE.replacen("Knight+YouCtrl", "Fox+YouCtrl", 1),
        SOURCE.replace("PresentZone$ Command", "PresentZone$ Battlefield"),
        SOURCE.replace("Secondary$ True", "Secondary$ False"),
        SOURCE.replace(
            "Command | IsPresent",
            "Command | NoResolvingCheck$ True | IsPresent",
        ),
        SOURCE.replace(
            "is in the command zone or on the battlefield",
            "is on the battlefield",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
