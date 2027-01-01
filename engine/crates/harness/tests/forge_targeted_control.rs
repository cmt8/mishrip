//! D-797. CR 113.7a, 602.2, 608.2b–c, 613.1b (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BIRD: &str = "Name:Test Courier\nManaCost:1\nTypes:Creature Bird\nPT:1/1\n\
 A:AB$ Draw | Cost$ T | NumCards$ 2 | SubAbility$ Pass | PlayerTurn$ True | SpellDescription$ Text.\n\
 SVar:Pass:DB$ GainControl | Defined$ Self | ValidTgts$ Opponent\nOracle:Text.";
const SHIELD: &str = "Name:Test Shelter\nManaCost:0\nTypes:Enchantment\nK:Flash\n\
 S:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Rebound\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";

fn scene(active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[BIRD, SHIELD, BOUNCE], &[]),
        797,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc
}

#[test]
fn cr_602_2_only_the_chosen_opponent_receives_the_tapped_permanent_after_drawing() {
    let mut sc = scene(A);
    let bird = sc.card(A, Battlefield, "Test Courier");
    sc.card(B, Battlefield, "Test Shelter");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("target opponent gains control of this creature")
            && text.contains("only during your turn"),
        "{text}"
    );
    s.activate("Test Courier");
    assert_eq!(s.options().len(), 1);
    s.target_player(C);
    assert!(s.st.object(bird).tapped);
    assert_eq!(chars(&s.st, bird).controller, A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(chars(&s.st, bird).controller, C);
    assert_eq!(s.st.object(bird).owner, A);
    assert!(s.st.object(bird).tapped);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert!(s.st.zones.hands[C.index()].is_empty());
}

#[test]
fn cr_608_2b_an_illegal_opponent_stops_the_draws_but_a_departed_source_does_not() {
    for shield in [true, false] {
        let mut sc = scene(A);
        let bird = sc.card(A, Battlefield, "Test Courier");
        let reply = if shield {
            "Test Shelter"
        } else {
            "Test Rebound"
        };
        sc.card(B, Hand, reply);
        let mut s = Script::new(sc.build());
        s.activate("Test Courier")
            .target_player(B)
            .pass()
            .cast(reply);
        if !shield {
            s.target_object(bird);
        }
        s.pass_all().pass_all();
        if shield {
            assert_eq!(chars(&s.st, bird).controller, A);
            assert!(s.st.zones.hands[A.index()].is_empty());
        } else {
            assert!(s.find(A, Hand, "Test Courier").is_some());
            assert_eq!(s.st.zones.hands[A.index()].len(), 3);
        }
    }
}

#[test]
fn no_activation_without_a_legal_target_or_on_another_turn() {
    for active in [A, B] {
        let mut sc = scene(active);
        let bird = sc.card(A, Battlefield, "Test Courier");
        if active == A {
            sc.card(B, Battlefield, "Test Shelter");
            sc.card(C, Battlefield, "Test Shelter");
        }
        let mut s = Script::new(sc.build());
        while s.who() != A {
            s.pass();
        }
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==bird)));
    }
}

#[test]
fn additional_control_modifiers_and_ambiguous_targets_are_blocked() {
    for extra in [
        "LoseControl$ EOT",
        "NewController$ You",
        "Untap$ True",
        "TargetMin$ 0",
        "TargetMax$ 2",
        "SubAbility$ More",
    ] {
        let bad = BIRD.replace(
            "ValidTgts$ Opponent",
            &format!("ValidTgts$ Opponent | {extra}"),
        );
        assert!(!forge_test_blockers(&bad).is_empty(), "{extra}");
    }
}

#[test]
fn cr_603_3d_a_trigger_selects_the_opponent_when_put_onto_the_stack() {
    const POST: &str = "Name:Test Post\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Pass | TriggerDescription$ Text.\n\
 SVar:Pass:DB$ GainControl | Defined$ Self | ValidTgts$ Player.Opponent\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[POST], &[]),
        797,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Post");
    let mut s = Script::new(sc.build());
    s.cast("Test Post").pass_all();
    let post = s.find(A, Battlefield, "Test Post").unwrap();
    assert_eq!(s.options().len(), 2);
    s.target_player(C).pass_all();
    assert_eq!(chars(&s.st, post).controller, C);
}
