//! D-988. See docs/rules-notes/d988-event-graveyard-targets.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FOX: &str = "Name:Test Mist Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const SAIL: &str = "Name:Test Mist Sled\nManaCost:2\nTypes:Artifact Vehicle\nPT:3/2\nOracle:";
const BANISH: &str = "Name:Test Mist Rust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DIVE: &str = "Name:Test Mist Turtle\nManaCost:0\nTypes:Creature Turtle\nPT:2/4\n\
T:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Card.Self | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Haul | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Haul:DB$ ChangeZone | Origin$ Graveyard | ValidTgts$ Creature,Vehicle | TargetsWithDefinedController$ TriggeredTarget | Destination$ Battlefield | GainControl$ True\nOracle:You may put it onto the battlefield under your control.";
const SWEEP: &str = "Name:Test Mist Hawk\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ DamageDoneOnce | CombatDamage$ True | ValidSource$ Creature.Bird+YouCtrl | ValidTarget$ Player | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | ValidTgts$ Card | TargetsWithDefinedController$ TriggeredTarget | TargetMin$ 0 | TargetMax$ 2 | Destination$ Exile | Origin$ Graveyard\nOracle:Text.";
const RAID: &str = "Name:Test Mist Shaman\nManaCost:0\nTypes:Creature Shaman\nPT:1/4\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ ChangeZone | ValidTgts$ Card | TargetsWithDefinedController$ TriggeredDefendingPlayer | Destination$ Exile | Origin$ Graveyard\nOracle:Text.";
fn setup(name: &str) -> (Script, Vec<ObjectId>) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, SAIL, BANISH, DIVE, SWEEP, RAID], &[]),
        988,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::BeginningOfCombat);
    let attacker = sc.card(A, Battlefield, name);
    sc.card(A, Hand, "Test Mist Rust");
    sc.card(A, Graveyard, "Test Mist Fox");
    sc.card(B, Graveyard, "Test Mist Fox");
    let targets = sc.cards(C, Graveyard, &["Test Mist Fox", "Test Mist Sled", "Forest"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    let who = if name == "Test Mist Shaman" {
        "defending player's graveyard"
    } else {
        "that player's graveyard"
    };
    assert!(text.contains(who), "{text}");
    s.pass_all().pick("attack C", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    if name != "Test Mist Shaman" {
        s.pass_all();
        while s.kind() == ChoiceKind::DeclareBlockers {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
    }
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.who(), A);
    (s, targets)
}
fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
}
#[test]
fn graveyard_owner_and_entering_controller_can_differ() {
    let (mut s, ids) = setup("Test Mist Turtle");
    assert_eq!(offered(&s), ids[..2]);
    assert!(s.decision().validate(&Response::Pick(vec![])).is_err());
    s.target_object(ids[1]).pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pick("take", |_, o| *o == OptionDesc::Accept);
        let sled = *g
            .st
            .zones
            .battlefield
            .iter()
            .find(|&&id| g.name(id) == "Test Mist Sled")
            .unwrap();
        assert_eq!(g.st.object(sled).owner, C);
        assert_eq!(controller_of(&g.st, sled), A);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn choosing_a_target_does_not_require_moving_it() {
    let (mut s, ids) = setup("Test Mist Turtle");
    s.target_object(ids[0])
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.object(ids[0]).zone, Graveyard);
}
#[test]
fn a_missing_target_cannot_be_replaced_with_another_copy() {
    let (mut s, ids) = setup("Test Mist Turtle");
    s.target_object(ids[0])
        .cast("Test Mist Rust")
        .target_object(ids[0])
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.battlefield.len(), 1);
    assert_eq!(s.st.zones.exile.len(), 1);
}
#[test]
fn each_card_in_an_optional_group_comes_from_one_damage_recipient() {
    for skip in [true, false] {
        let (mut s, ids) = setup("Test Mist Hawk");
        assert_eq!(offered(&s), ids);
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(ids[1]);
            assert_eq!(offered(&s), [ids[0], ids[2]]);
            s.target_object(ids[2])
                .cast("Test Mist Rust")
                .target_object(ids[1])
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), if skip { 0 } else { 2 });
        assert_eq!(s.st.object(ids[0]).zone, Graveyard);
    }
}
#[test]
fn the_defender_is_known_before_damage() {
    let (mut s, ids) = setup("Test Mist Shaman");
    assert_eq!(s.st.player(C).life, 40);
    assert_eq!(offered(&s), ids);
    s.target_object(ids[2]).pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
}
#[test]
fn ambiguous_or_conflicting_ownership_stays_blocked() {
    for bad in [
        RAID.replace("TriggeredDefendingPlayer", "TriggeredTarget"),
        DIVE.replace("TriggeredTarget", "TriggeredDefendingPlayer"),
        DIVE.replace("Creature,Vehicle", "Creature.YouOwn"),
        SWEEP.replace("ValidTarget$ Player", "ValidTarget$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
