//! D-2492. CR 400.7e, 603.2c, 603.4, 603.7b-d, 603.10a.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers_in, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Test Salt Gate";
const LAND: &str = "Test Salt Flats";
const GATE: &str = "Name:Test Salt Gate\nManaCost:1\nTypes:Enchantment\n\
T:Mode$ Sacrificed | ValidPlayer$ You | ValidCard$ Desert.YouCtrl | Execute$ Later | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
T:Mode$ ChangesZone | ValidCard$ Desert.YouOwn | Origin$ Hand,Library | Destination$ Graveyard | TriggerZones$ Battlefield | Execute$ Later | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Raise | TriggerDescription$ Text.\n\
SVar:Raise:DB$ ChangeZone | Defined$ Spawner>TriggeredCard | GainControl$ True | Origin$ Graveyard | Destination$ Battlefield\n\
T:Mode$ Phase | IsPresent$ Desert.YouCtrl | PresentCompare$ GE5 | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Army | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Army:DB$ Token | TokenAmount$ N | PumpKeywords$ Haste | TokenScript$ test_salt_cat | TokenOwner$ You\nSVar:N:Count$Valid Desert.YouCtrl\nOracle:It returns to the battlefield under your control.";
const FLATS: &str = "Name:Test Salt Flats\nManaCost:no cost\nTypes:Land Desert\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str =
    "Name:Test Salt Cat\nManaCost:no cost\nTypes:Creature Cat\nColors:green\nPT:1/1\nOracle:";
const CLAIM: &str = "Name:Test Salt Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const MILL: &str = "Name:Test Salt Wind\nManaCost:0\nTypes:Instant\nA:SP$ Mill | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const DISCARD: &str = "Name:Test Salt Loss\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Mode$ Hand | Defined$ You | SpellDescription$ Text.\nOracle:Text.";
const VOID: &str = "Name:Test Salt Void\nManaCost:2\nTypes:Enchantment\n\
R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Away | Description$ Text.\n\
SVar:Away:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const CLEAR: &str = "Name:Test Salt Clear\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Salt Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene(p: PlayerId, step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(
            &[GATE, FLATS, CLAIM, MILL, DISCARD, VOID, CLEAR, REMOVE],
            &[("test_salt_cat", CAT)],
        ),
        2492,
    );
    sc.turn(p, step);
    sc.card(A, Battlefield, WATCH);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
#[test]
fn own_discard_and_mill_return_once_even_if_the_watcher_leaves() {
    for zone in [Hand, Library] {
        let mut sc = scene(A, Step::PostcombatMain);
        let spell = if zone == Hand {
            "Test Salt Loss"
        } else {
            "Test Salt Wind"
        };
        sc.card(A, zone, LAND);
        sc.card(A, Hand, spell);
        sc.card(B, Hand, "Test Salt Fall");
        let mut s = Script::new(sc.build());
        let gate = s.find(A, Battlefield, WATCH).unwrap();
        let text = rules_text(s.st.card_def(gate)).join(" ");
        assert!(
            text.contains("sacrifice")
                && text.contains("your next end step")
                && text.contains("Desert"),
            "{text}"
        );
        s.cast(spell).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.find(A, Graveyard, LAND).is_some());
        s.pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        s.pass()
            .cast("Test Salt Fall")
            .target_object(gate)
            .pass_all();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.turn.step, Step::End);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert!(g.st.delayed.is_empty());
            assert!(g.find(A, Battlefield, LAND).is_some());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn stolen_sacrifice_finds_the_first_public_destination_and_returns_under_the_sacrificers_control() {
    for redirect in [false, true] {
        let mut sc = scene(A, Step::PostcombatMain);
        let land = sc.card(B, Battlefield, LAND);
        sc.card(A, Hand, "Test Salt Claim");
        if redirect {
            sc.card(A, Battlefield, "Test Salt Void");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Salt Claim").target_object(land).pass_all();
        s.activate(LAND);
        assert_eq!(s.st.stack.len(), 2);
        assert!(
            s.find(B, if redirect { Exile } else { Graveyard }, LAND)
                .is_some()
        );
        s.pass_all().pass_all().pass_all();
        assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::End, 1));
        s.pass_all();
        let new =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| s.name(id) == LAND)
                .unwrap();
        assert_eq!(s.st.object(new).owner, B);
        assert_eq!(chars(&s.st, new).controller, A);
    }
}
#[test]
fn a_later_move_breaks_the_link_before_or_after_scheduling() {
    for before in [false, true] {
        let mut sc = scene(A, Step::PostcombatMain);
        sc.card(A, Battlefield, LAND);
        sc.card(A, Hand, "Test Salt Clear");
        let mut s = Script::new(sc.build());
        s.activate(LAND);
        if !before {
            s.pass_all();
        }
        let card = s.find(A, Graveyard, LAND).unwrap();
        s.cast("Test Salt Clear").target_object(card).pass_all();
        if before {
            s.pass_all();
        }
        assert_eq!(s.st.delayed.len(), 1);
        s.pass_all().pass_all();
        assert_eq!((s.st.turn.step, s.st.stack.len()), (Step::End, 1));
        s.pass_all();
        assert!(s.find(A, Exile, LAND).is_some());
        assert!(s.find(A, Battlefield, LAND).is_none());
    }
}
#[test]
fn wait_for_the_correct_players_end_step() {
    let mut sc = scene(B, Step::PostcombatMain);
    sc.card(A, Battlefield, LAND);
    let mut s = Script::new(sc.build());
    s.pass().activate(LAND).pass_all().pass_all().pass_all();
    assert_eq!((s.st.turn.active, s.st.turn.step), (B, Step::End));
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.delayed.len(), 1);
    for _ in 0..50 {
        if s.st.turn.active == A && s.st.turn.step == Step::End {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            k => panic!("{k:?}"),
        }
    }
    assert_eq!(
        (s.st.turn.active, s.st.turn.step, s.st.stack.len()),
        (A, Step::End, 1)
    );
    s.pass_all();
    assert!(s.find(A, Battlefield, LAND).is_some());
}
#[test]
fn destruction_opposing_mill_and_a_redirected_mill_do_not_trigger() {
    let mut sc = scene(A, Step::PostcombatMain);
    let land = sc.card(A, Battlefield, LAND);
    sc.card(A, Hand, "Test Salt Fall");
    let mut s = Script::new(sc.build());
    s.cast("Test Salt Fall").target_object(land).pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, LAND).is_some());
    for p in [A, B] {
        let mut sc = scene(p, Step::PostcombatMain);
        sc.card(p, Library, LAND);
        sc.card(p, Hand, "Test Salt Wind");
        if p == A {
            sc.card(A, Battlefield, "Test Salt Void");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Salt Wind").pass_all();
        assert!(s.st.stack.is_empty() && s.st.delayed.is_empty());
        assert!(
            s.find(p, if p == A { Exile } else { Graveyard }, LAND)
                .is_some()
        );
    }
}
#[test]
fn combat_rechecks_threshold_and_uses_current_number() {
    for n in [4, 5, 6] {
        let mut sc = scene(A, Step::PrecombatMain);
        let lands = sc.cards(A, Battlefield, &vec![LAND; n]);
        sc.card(A, Hand, "Test Salt Fall");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(n >= 5));
        if n >= 5 {
            s.cast("Test Salt Fall")
                .target_object(lands[0])
                .pass_all()
                .pass_all();
        }
        let cats: Vec<_> =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .filter(|&id| s.name(id) == "Test Salt Cat")
                .collect();
        assert_eq!(cats.len(), if n == 6 { 5 } else { 0 });
        assert!(cats.iter().all(|&id| chars(&s.st, id).has(Keyword::Haste)));
    }
}
#[test]
fn mismatched_secondary_and_different_delays_stay_blocked() {
    let check = |s: &str| forge_test_blockers_in(&[s, FLATS], &[("test_salt_cat", CAT)]);
    assert_eq!(check(GATE), Vec::<String>::new());
    for invalid in [
        GATE.replace("Desert.YouOwn", "Forest.YouOwn"),
        GATE.replace("Hand,Library", "Any"),
        GATE.replace("GainControl$ True", "GainControl$ False"),
        GATE.replace("End of Turn", "Upkeep"),
    ] {
        assert!(!check(&invalid).is_empty(), "{invalid}");
    }
}
