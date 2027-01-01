//! D-359. CR 307.5a, 603.7g, 514.3a. See docs/rules-notes/d359-cast-before-cleanup.md.
use card_model::Keyword;
use engine_core::{
    Event, GameConfig, PlayerId, layers::chars, testing::Scenario, turn::Step, view::player_view,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Pale Curtain";
const CARD: &str =
    "Name:Test Pale Curtain\nManaCost:0\nTypes:Enchantment\nK:MayFlashSac\nOracle:Text.";
const CALL: &str = "Name:Test Call\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Return\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Enchantment | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stillness\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";
const NEGATE: &str = "Name:Test Quiet\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn scene(active: PlayerId, step: Step, hand: &[&str]) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CARD, CALL, TAKE, RETURN, STOP, NEGATE], &[]),
        359,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Hand, "Test Claim");
    sc.cards(A, Hand, hand);
    sc.turn(active, step);
    Script::new(sc.build())
}
fn cleanups(s: &Script) -> usize {
    s.count(|e| {
        matches!(
            e,
            Event::StepBegan {
                step: Step::Cleanup
            }
        )
    })
}

#[test]
fn cr_307_5a_main_phase_requires_priority_with_empty_stack() {
    for active in [A, B] {
        let mut s = scene(active, Step::PostcombatMain, &[NAME, "Test Call"]);
        if active == B {
            s.pass();
        }
        let card = s.find(A, Hand, NAME).unwrap();
        assert!(!chars(&s.st, card).has(Keyword::Flash));
        s.cast(NAME).pay().pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(active != A));
    }
    let mut s = scene(A, Step::PrecombatMain, &[NAME, "Test Call"]);
    s.cast("Test Call").pay().cast(NAME).pay().pass_all();
    assert_eq!(s.st.delayed.len(), 1);
}

#[test]
fn cr_514_3a_the_trigger_follows_the_spell_then_cleanup_repeats() {
    let mut s = scene(A, Step::End, &[NAME]);
    s.cast(NAME).pay();
    let spell = s.st.stack.last().unwrap().id;
    assert_eq!(s.st.delayed[0].objects, [spell]);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.pass_all();
        let id = game.find(A, Battlefield, NAME).unwrap();
        assert_ne!(id, spell);
        assert_eq!(player_view(&game.st, B).delayed[0].objects, [id]);
        game.pass_all();
        assert_eq!(game.st.turn.step, Step::Cleanup);
        assert_eq!(game.st.stack.len(), 1);
        assert!(game.st.delayed.is_empty());
        assert_eq!(game.find(A, Battlefield, NAME), Some(id));
        game.pass_all();
        assert!(game.find(A, Graveyard, NAME).is_some());
        assert_eq!(
            game.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==A)),
            1
        );
        game.pass_all();
        assert_eq!(cleanups(game), 2);
        assert_eq!(game.st.turn.active, B);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_603_7g_caster_controls_the_trigger_and_current_controller_sacrifices() {
    let mut s = scene(A, Step::End, &[NAME]);
    s.cast(NAME).pay().pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.pass()
        .cast("Test Claim")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.last().unwrap().controller, A);
    assert_eq!(chars(&s.st, id).controller, B);
    s.pass_all();
    assert_eq!(
        s.count(|e| matches!(e,Event::Sacrificed{player,..} if *player==B)),
        1
    );
    assert!(s.find(A, Graveyard, NAME).is_some());
}

#[test]
fn cr_603_7c_a_countered_spell_or_departed_permanent_is_not_sacrificed() {
    for countered in [true, false] {
        let mut s = scene(A, Step::End, &[NAME, "Test Quiet", "Test Return"]);
        s.cast(NAME).pay();
        if countered {
            let id = s.st.stack.last().unwrap().id;
            s.cast("Test Quiet").target_object(id).pay().pass_all();
        } else {
            s.pass_all();
            let id = s.find(A, Battlefield, NAME).unwrap();
            s.cast("Test Return").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::Cleanup);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    }
}

#[test]
fn cr_514_3a_a_cast_during_cleanup_waits_for_the_following_cleanup() {
    let mut s = scene(A, Step::End, &[NAME, NAME, "Test Stillness"]);
    s.cast(NAME).pay().pass_all().pass_all();
    let first = s.find(A, Battlefield, NAME).unwrap();
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Stillness")
        .target_object(ability)
        .pay()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::Cleanup);
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    s.pass_all();
    assert_eq!(cleanups(&s), 2);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass_all();
    assert_eq!(cleanups(&s), 3);
    assert_eq!(s.find(A, Battlefield, NAME), Some(first));
    assert!(s.find(A, Graveyard, NAME).is_some());
}

#[test]
fn permission_requires_one_supported_keyword_and_a_permanent() {
    assert!(forge_test_blockers(CARD).is_empty());
    for bad in [
        CARD.replace("Enchantment", "Instant"),
        CARD.replace("MayFlashSac", "MayFlashSac:2"),
        CARD.replace("MayFlashSac", "MayFlashSac\nK:MayFlashSac"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
