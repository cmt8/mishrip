//! D-2430. CR 113.7a, 119.3, 508.5, 509.3g, 608.2h and 702.36b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Shale Fox";
const FOX: &str = "Name:Test Shale Fox\nManaCost:2 B\nTypes:Creature Fox\nPT:2/4\nK:Fear\n\
T:Mode$ AttackerUnblocked | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Lose | TriggerDescription$ Text.\n\
SVar:Lose:DB$ LoseLife | Defined$ TriggeredDefendingPlayer | LifeAmount$ N\n\
SVar:N:Count$ValidGraveyard Card.DefenderCtrl\nOracle:Fear";
const WALKER: &str = "Name:Test Shale Warden\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Shale Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GUARD: &str =
    "Name:Test Shale Guard\nManaCost:1\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:";
const DUCK: &str = "Name:Test Shale Duck\nManaCost:1 U\nTypes:Creature Bird\nPT:2/2\nOracle:";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[FOX, WALKER, LIFT, GUARD, DUCK], &[]),
        2430,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Graveyard, "Forest");
    sc.cards(B, Graveyard, &["Forest", "Test Shale Duck"]);
    sc.cards(
        C,
        Graveyard,
        &["Forest", "Forest", "Test Shale Guard", "Test Shale Warden"],
    );
    let fox = sc.card(A, Battlefield, NAME);
    (sc, fox)
}
fn attack(sc: Scenario, fox: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fox)).join(" ");
    assert!(
        text.contains("defending player") && text.contains("graveyard"),
        "{text}"
    );
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: fox,
            defender: B,
        }
    });
    assert!(s.st.stack.is_empty());
    s.pass_all();
    s
}
#[test]
fn a_defenders_response_changes_the_count_even_if_the_source_leaves() {
    let (mut sc, fox) = scene();
    sc.card(B, Hand, "Test Shale Lift");
    let mut s = attack(sc, fox);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].facts.player, Some(B));
    s.pass()
        .cast("Test Shale Lift")
        .target_object(fox)
        .pass_all();
    assert!(s.find(A, Hand, NAME).is_some());
    assert_eq!(s.st.zones.graveyards[1].len(), 3);
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resumed] {
        g.pass_all();
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [40, 37, 40]);
    }
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn a_planeswalkers_controller_loses_life_before_damage() {
    let (mut sc, _) = scene();
    let walker = sc.card(C, Battlefield, "Test Shale Warden");
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let mut s = Script::new(sc.build());
    s.pass_all().pick("walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==walker)).pass_all();
    assert_eq!(s.st.stack[0].facts.player, Some(C));
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [40, 40, 36]);
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
}
#[test]
fn a_legal_block_still_counts_when_the_blocker_is_removed() {
    let (mut sc, fox) = scene();
    let guard = sc.card(B, Battlefield, "Test Shale Guard");
    let duck = sc.card(B, Battlefield, "Test Shale Duck");
    sc.card(A, Hand, "Test Shale Lift");
    let mut s = attack(sc, fox);
    assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
    assert!(
        !s.options()
            .iter()
            .any(|o| matches!(o,OptionDesc::Block{blocker,..}if *blocker==duck))
    );
    s.pick("block", |_, o| {
        *o == OptionDesc::Block {
            blocker: guard,
            attacker: fox,
        }
    });
    assert!(s.st.stack.is_empty());
    s.cast("Test Shale Lift").target_object(guard).pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn other_owners_unrelated_attackers_and_targets_require_separate_handling() {
    for (from, to) in [
        ("Card.Self", "Creature.YouCtrl"),
        ("TriggeredDefendingPlayer", "You"),
        ("Card.DefenderCtrl", "Card.DefenderCtrl+Artifact"),
        ("Defined$ TriggeredDefendingPlayer", "ValidTgts$ Player"),
    ] {
        let changed = FOX.replace(from, to);
        assert!(!forge_test_blockers(&changed).is_empty(), "{changed}");
    }
}

#[test]
fn the_same_count_can_belong_to_an_attack_or_become_blocked_trigger() {
    for event in ["Attacks", "AttackerBlocked"] {
        let script = FOX.replace("AttackerUnblocked", event);
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&script, GUARD], &[]),
            2430,
        );
        sc.turn(A, Step::BeginningOfCombat);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        let fox = sc.card(A, Battlefield, NAME);
        sc.card(B, Graveyard, "Forest");
        sc.card(B, Battlefield, "Test Shale Guard");
        let mut s = Script::new(sc.build());
        s.pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: fox,
                defender: B,
            }
        });
        if event == "AttackerBlocked" {
            assert!(s.st.stack.is_empty());
            s.pass_all()
                .pick("block", |_, o| matches!(o, OptionDesc::Block { .. }));
        }
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.st.player(B).life, 39);
    }
}
