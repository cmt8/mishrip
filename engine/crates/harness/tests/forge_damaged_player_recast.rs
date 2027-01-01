//! D-2008. A target chosen at combat damage, a cast chosen on resolution.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Echo Fox";
const FOX: &str = "Name:Test Echo Fox\nManaCost:1 U\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Card.Self | ValidTarget$ Player | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Borrow | TriggerDescription$ Text.\n\
 SVar:Borrow:DB$ Play | TgtZone$ Graveyard | ValidTgts$ Sorcery.OwnedBy Player.TriggeredTarget,Instant.OwnedBy Player.TriggeredTarget | ValidSA$ Spell | Optional$ True | WithoutManaCost$ True | ReplaceGraveyard$ Exile\nOracle:Text.";
const SUN: &str = "Name:Test Borrowed Sun\nManaCost:3 W W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 6\nOracle:Text.";
const STOP: &str = "Name:Test Frost Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const BACK: &str = "Name:Test Frost Wave\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | TargetType$ Spell | ValidTgts$ Card | Origin$ Stack | Destination$ Hand | TgtZone$ Stack | SpellDescription$ Text.\nOracle:Text.";
const AWAY: &str = "Name:Test Frost Crack\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
fn attack() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, SUN, STOP, BACK, AWAY], &[]),
        2008,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
        sc.cards(p, Graveyard, &[NAME, "Test Frost Stop"]);
    }
    let fox = sc.card(A, Battlefield, NAME);
    let id = sc.card(C, Graveyard, "Test Borrowed Sun");
    sc.cards(B, Hand, &["Test Frost Stop", "Test Frost Wave"]);
    sc.card(A, Hand, "Test Frost Crack");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(
        text.contains("that player's graveyard")
            && text.contains("into a graveyard, exile")
            && text.contains("without paying"),
        "{text}"
    );
    s.pass_all()
        .pick("attack C", |_, o| {
            matches!(o, OptionDesc::Attack { defender: C, .. })
        })
        .pass_all();
    while s.kind() == ChoiceKind::DeclareBlockers {
        s.respond(Response::Pick(vec![]));
    }
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseTargets { .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    for o in s.options() {
        let OptionDesc::Target {
            target: Target::Object(obj),
        } = o
        else {
            panic!("{o:?}")
        };
        assert_eq!(s.st.object(*obj).owner, C);
        assert_ne!(s.name(*obj), NAME);
    }
    (s, id)
}
#[test]
fn cr_603_5_a_mandatory_target_and_one_optional_cast() {
    let (mut s, id) = attack();
    s.target_object(id).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.st.object(id).zone, Graveyard);
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_608_2b_a_missing_target_cancels_the_offer() {
    let (mut s, id) = attack();
    s.target_object(id)
        .cast("Test Frost Crack")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(C, Exile, "Test Borrowed Sun").is_some());
    assert!(s.find(C, Graveyard, "Test Frost Stop").is_some());
}
#[test]
fn cr_614_1a_replace_a_graveyard_destination_only_on_the_new_spell() {
    for response in [None, Some("Test Frost Stop"), Some("Test Frost Wave")] {
        let (mut s, id) = attack();
        s.target_object(id).pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0])).pay();
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, A);
            if let Some(name) = response {
                g.pass().cast(name).target("Test Borrowed Sun");
            }
            g.pass_all();
            let zone = if response == Some("Test Frost Wave") {
                Hand
            } else {
                Exile
            };
            assert!(g.find(C, zone, "Test Borrowed Sun").is_some());
            assert_eq!(
                g.st.player(A).life,
                if response.is_none() { 46 } else { 40 }
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn reject_mismatched_owners_trigger_and_replacement() {
    for bad in [
        FOX.replace("Sorcery.OwnedBy Player.TriggeredTarget", "Sorcery.OppOwn"),
        FOX.replace("TriggeredTarget", "TriggeredPlayer"),
        FOX.replace("CombatDamage$ True", "CombatDamage$ False"),
        FOX.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Hand"),
        FOX.replace("WithoutManaCost$ True", "WithoutManaCost$ False"),
        FOX.replace("TgtZone$", "TargetMax$ 2 | TgtZone$"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2295. Both owner references use the abbreviated event player.
const CUTTER: &str = "Name:Test Echo Cutter
ManaCost:3
Types:Artifact Vehicle
PT:3/4
K:Crew:2
S:Mode$ CantBlockBy | ValidAttacker$ Card.Self | ValidBlocker$ Card.nonVehicle
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Echo | OptionalDecider$ You | CombatDamage$ True | TriggerDescription$ Text.
SVar:Echo:DB$ Play | ValidTgts$ Instant.OwnedBy TriggeredTarget,Sorcery.OwnedBy TriggeredTarget | TgtZone$ Graveyard | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True | ReplaceGraveyard$ Exile
Oracle:Crew 2";
const PILOT: &str = "Name:Test Echo Pilot\nManaCost:2\nTypes:Creature Fox Pilot\nPT:2/2\nOracle:";

fn crew(s: &mut Script, pilot: ObjectId) {
    s.activate("Test Echo Cutter")
        .pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot });
    if s.kind() == ChoiceKind::TapForCost {
        s.pick("done", |_, o| *o == OptionDesc::Decline);
    }
    s.pass_all();
}

#[test]
fn only_a_vehicle_can_block_and_only_the_damaged_players_cards_can_be_cast() {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CUTTER, PILOT, SUN, STOP], &[]),
        2295,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
        sc.cards(p, Graveyard, &["Test Echo Pilot", "Test Frost Stop"]);
    }
    let attacker = sc.card(A, Battlefield, "Test Echo Cutter");
    let pilot = sc.card(A, Battlefield, "Test Echo Pilot");
    let blocker = sc.card(B, Battlefield, "Test Echo Cutter");
    let other = sc.card(B, Battlefield, "Test Echo Pilot");
    sc.card(B, Battlefield, "Test Echo Pilot");
    let sun = sc.card(B, Graveyard, "Test Borrowed Sun");
    let mut s = Script::new(sc.build());
    crew(&mut s, pilot);
    s.pass();
    crew(&mut s, other);
    s.pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Block { attacker, blocker }]);
    s.respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert_eq!(s.options().len(), 2);
    for option in s.options() {
        let OptionDesc::Target {
            target: Target::Object(card),
        } = option
        else {
            panic!("{option:?}")
        };
        assert_eq!(s.st.object(*card).owner, B);
        assert_ne!(s.name(*card), "Test Echo Pilot");
    }
    s.target_object(sun).pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert_eq!(s.st.player(A).life, 26);
    assert!(s.find(B, Exile, "Test Borrowed Sun").is_some());
}

#[test]
fn both_owner_spellings_require_the_same_damage_recipient() {
    for order in [
        CUTTER.to_owned(),
        CUTTER.replace(
            "Instant.OwnedBy TriggeredTarget,Sorcery.OwnedBy TriggeredTarget",
            "Sorcery.OwnedBy TriggeredTarget,Instant.OwnedBy TriggeredTarget",
        ),
    ] {
        assert!(forge_test_blockers(&order).is_empty());
        for wrong in ["Instant.OppOwn", "Instant.OwnedBy TriggeredPlayer"] {
            assert!(
                !forge_test_blockers(&order.replace("Instant.OwnedBy TriggeredTarget", wrong))
                    .is_empty()
            );
        }
    }
}
