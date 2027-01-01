//! D-310. See docs/rules-notes/d310-animate-loss.md.
use card_model::Keyword::{Flying, Hexproof, Indestructible};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{GameConfig, PlayerId};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SHELL: &str = "Name:Test Cloud Shell\nManaCost:0\nTypes:Creature Crab\nPT:1/3\nK:Flash\nK:Hexproof\nK:Indestructible\nK:Flying\nOracle:Text.";
const BANNER: &str = "Name:Test Cloud Banner\nManaCost:0\nTypes:Artifact\nK:Hexproof\nK:Indestructible\nOracle:Text.";
const TIDE: &str = "Name:Test Wide Tide\nManaCost:0\nTypes:Artifact\n\
    A:AB$ AnimateAll | Cost$ T | ValidCards$ Permanent.OppCtrl | RemoveKeywords$ Hexproof & Indestructible | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test Falling Star\nManaCost:0\nTypes:Instant\n\
    A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(tide: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[tide, SHELL, BANNER, END], &[]),
        310,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Wide Tide");
    sc
}

#[test]
fn opponent_permanents_can_be_targeted_and_destroyed_after_resolution() {
    let mut sc = scene(TIDE);
    let mine = sc.card(A, Battlefield, "Test Cloud Shell");
    let theirs = sc.card(B, Battlefield, "Test Cloud Shell");
    let other = sc.card(C, Battlefield, "Test Cloud Banner");
    sc.card(A, Hand, "Test Falling Star");
    let mut s = Script::new(sc.build());
    s.activate("Test Wide Tide").pay();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for play in [&mut s, &mut replay] {
        assert!(chars(&play.st, theirs).has(Hexproof));
        play.pass_all();
        for k in [Hexproof, Indestructible] {
            assert!(chars(&play.st, mine).has(k));
            assert!(!chars(&play.st, theirs).has(k));
            assert!(!chars(&play.st, other).has(k));
        }
        assert!(chars(&play.st, theirs).has(Flying));
        play.cast("Test Falling Star")
            .target_object(theirs)
            .pay()
            .pass_all();
        assert!(play.find(B, Graveyard, "Test Cloud Shell").is_some());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn creature_entering_later_is_unaffected_and_the_effect_expires_at_cleanup() {
    let mut sc = scene(TIDE);
    let old = sc.card(C, Battlefield, "Test Cloud Banner");
    sc.card(B, Hand, "Test Cloud Shell");
    let mut s = Script::new(sc.build());
    s.activate("Test Wide Tide").pay().pass_all().pass();
    assert_eq!(s.who(), B);
    s.cast("Test Cloud Shell").pay().pass_all();
    let new = s.find(B, Battlefield, "Test Cloud Shell").unwrap();
    assert!(chars(&s.st, new).has(Hexproof));
    assert!(!chars(&s.st, old).has(Hexproof));
    for _ in 0..80 {
        if s.st.turn.active == B {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(chars(&s.st, old).has(Hexproof));
    assert!(chars(&s.st, old).has(Indestructible));
}

#[test]
fn targeted_loss_and_an_unlimited_duration() {
    let single = TIDE.replace("AnimateAll", "Animate").replace(
        "ValidCards$ Permanent.OppCtrl",
        "ValidTgts$ Creature | Duration$ Permanent",
    );
    let mut sc = scene(&single);
    let id = sc.card(A, Battlefield, "Test Cloud Shell");
    let mut s = Script::new(sc.build());
    s.activate("Test Wide Tide")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(!chars(&s.st, id).has(Hexproof));
    assert!(!chars(&s.st, id).has(Indestructible));
    assert!(chars(&s.st, id).has(Flying));
}

#[test]
fn unknown_keyword_mixed_grants_and_unsupported_durations_are_never_ignored() {
    for bad in [
        "Flying & Future",
        "Flying | Keywords$ Flying",
        "Flying | Duration$ UntilYourNextEndStep",
        "Flying | RemoveAllAbilities$ True",
    ] {
        let card = TIDE.replace("Hexproof & Indestructible", bad);
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
