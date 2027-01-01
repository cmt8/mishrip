//! D-1414. Target controllers are fixed on announcement. The reward uses destruction LKI.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MACHINE: &str = "Test Iron Clock";
const SOURCE: &str = "Name:Test Iron Clock\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mine | TriggerDescription$ Text.\n\
SVar:Mine:DB$ Destroy | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | RememberLKI$ True | SubAbility$ Reward\n\
SVar:Reward:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | ConditionDefined$ RememberedLKI | ConditionPresent$ Creature.YouCtrl | ConditionCompare$ GE1 | CounterNum$ 3 | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:Seats:PlayerCountPlayers$Amount\nOracle:Text.";
const FOX: &str = "Name:Test Clock Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Stone Bird\nManaCost:1\nTypes:Creature Bird\nPT:1/1\nK:Indestructible\nOracle:Indestructible";
const TAKE: &str = "Name:Test Clock Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Gain control of target creature.";
const GATE: &str = "Name:Test Clock Gate\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Battlefield | Destination$ Graveyard | ValidLKI$ Creature | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const KILL: &str = "Name:Test Clock Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Destroy target artifact.";

fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(SOURCE), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, FOX, STONE, TAKE, GATE, KILL], &[]),
        1414,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.cards(A, Hand, &[MACHINE, "Test Clock Claim", "Test Clock Break"]);
    sc.card(B, Hand, "Test Clock Claim");
    sc
}
fn counters(s: &Script) -> u32 {
    s.st.object(s.find(A, Battlefield, MACHINE).unwrap())
        .counters_of(K::PlusOne)
}

#[test]
fn reward_uses_pre_move_control_even_with_a_new_destination() {
    for redirected in [false, true] {
        let mut sc = scene();
        let mine = sc.card(B, Battlefield, "Test Clock Fox");
        let theirs = sc.card(C, Battlefield, "Test Clock Fox");
        if redirected {
            sc.card(B, Battlefield, "Test Clock Gate");
        }
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, MACHINE).unwrap())).join(" ");
        assert!(
            words.contains("each player")
                && words.contains("you controlled was destroyed this way"),
            "{words}"
        );
        s.cast("Test Clock Claim").target_object(mine).pass_all();
        s.cast(MACHINE).pass_all().target_object(mine);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for s in [&mut s, &mut replay] {
            s.target_object(theirs).pass_all();
            let to = if redirected { Exile } else { Graveyard };
            for p in [B, C] {
                assert!(s.find(p, to, "Test Clock Fox").is_some());
            }
            assert_eq!(counters(s), 3);
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}

#[test]
fn a_skipped_or_protected_creature_never_earns_a_reward() {
    for mode in ["skip", "shield", "indestructible", "control"] {
        let mut sc = scene();
        let mine = sc.card(
            A,
            Battlefield,
            if mode == "indestructible" {
                "Test Stone Bird"
            } else {
                "Test Clock Fox"
            },
        );
        if mode == "shield" {
            sc.counters(mine, K::SHIELD, 1);
        }
        let theirs = sc.card(B, Battlefield, "Test Clock Fox");
        let mut s = Script::new(sc.build());
        s.cast(MACHINE).pass_all();
        if mode == "skip" {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(mine);
        }
        s.target_object(theirs);
        if mode == "control" {
            s.pass()
                .cast("Test Clock Claim")
                .target_object(mine)
                .pass_all();
        }
        s.pass_all();
        assert!(s.st.objects.contains_key(&mine));
        assert_eq!(s.st.object(mine).counters_of(K::SHIELD), 0);
        assert!(s.find(B, Graveyard, "Test Clock Fox").is_some());
        assert_eq!(counters(&s), 0);
    }
}
#[test]
fn an_empty_choice_resolves_and_a_departed_source_is_not_needed_to_destroy() {
    for leave in [false, true] {
        let mut sc = scene();
        let mine = sc.card(A, Battlefield, "Test Clock Fox");
        let mut s = Script::new(sc.build());
        s.cast(MACHINE).pass_all();
        let id = s.find(A, Battlefield, MACHINE).unwrap();
        if leave {
            s.target_object(mine)
                .cast("Test Clock Break")
                .target_object(id)
                .pass_all()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Clock Fox").is_some());
            assert_eq!(
                s.st.object(s.find(A, Graveyard, MACHINE).unwrap())
                    .counters_of(K::PlusOne),
                0
            );
        } else {
            s.respond(Response::Pick(vec![])).pass_all();
            assert!(s.st.objects.contains_key(&mine));
            assert_eq!(counters(&s), 0);
        }
    }
}
#[test]
fn other_lki_and_target_patterns_are_rejected() {
    for (old, new) in [
        ("Creature.YouCtrl", "Creature.OppCtrl"),
        ("RememberedLKI", "Remembered"),
        ("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        ("CounterNum$ 3", "CounterNum$ X"),
        ("GE1", "GE2"),
        ("PlayerCountPlayers", "PlayerCountOpponents"),
    ] {
        assert!(
            !forge_test_blockers(&SOURCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

#[test]
fn per_opponent_destruction_without_a_reward_stays_separate() {
    let ordinary = "Name:Test Iron Shadow\nManaCost:0\nTypes:Artifact\n\
    T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ruin | TriggerDescription$ Text.\n\
    SVar:Ruin:DB$ Destroy | ValidTgts$ Creature.OppCtrl,Planeswalker.OppCtrl | TargetMin$ 0 | TargetMax$ Others | TargetsForEachPlayer$ True\n\
    SVar:Others:PlayerCountOpponents$Amount\nOracle:Text.";
    assert!(forge_test_blockers(ordinary).is_empty());
}
