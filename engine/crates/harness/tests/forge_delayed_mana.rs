//! D-414. See docs/rules-notes/d414-delayed-mana.md.
use engine_core::mana::ManaType::{Blue, Green};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WIND: &str = "Test West Wind";
const GALE: &str = "Name:Test West Wind\nManaCost:0\nTypes:Instant\n\
A:SP$ Effect | Triggers$ Call | SpellDescription$ Text.\n\
SVar:Call:Mode$ TapsForMana | ValidCard$ Island | Execute$ Echo | Static$ True | TriggerDescription$ Text.\n\
SVar:Echo:DB$ Mana | Produced$ U | Amount$ 1 | Defined$ TriggeredActivator\nOracle:Text.";
const REEF: &str = "Name:Test Outer Reef\nManaCost:no cost\nTypes:Land Island\nOracle:";
const LOST: &str = "Name:Test Last Reef\nManaCost:no cost\nTypes:Land Island\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Two Signals\nManaCost:U U\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn scene(wind: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[wind, REEF, LOST, PAIR], &[]),
        414,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, WIND);
    sc
}
#[test]
fn cr_603_7a_not_until_it_resolves_and_then_for_each_player() {
    let mut sc = scene(GALE);
    sc.cards(A, Battlefield, &["Island", "Test Outer Reef", "Forest"]);
    sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast(WIND);
    let origin = s.st.stack[0].id;
    s.tap("Island", Blue);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
    s.pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(player_view(&s.st, B).delayed.len(), 1);
    s.tap("Forest", Green).tap("Test Outer Reef", Blue);
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    assert!(s.st.stack.is_empty());
    s.pass().tap("Island", Blue);
    assert_eq!(s.st.player(B).mana_pool.total(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaAdded{mana:Blue,source:Some(src),..}if *src==origin)),
        2
    );
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_605_4a_immediate_mana_pays_for_the_same_spell_and_replays() {
    let mut sc = scene(GALE);
    sc.card(B, Battlefield, "Island");
    sc.card(B, Hand, "Test Two Signals");
    let mut s = Script::new(sc.build());
    s.cast(WIND).pass_all().pass();
    s.cast("Test Two Signals");
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    assert!(player_view(&s.st, A).decision.is_none());
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pay().pass_all();
        assert!(game.st.player(B).mana_pool.is_empty());
        assert_eq!(game.st.zones.hands[B.index()].len(), 2);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_106_12_a_sacrifice_without_tapping_does_not_trigger() {
    let mut sc = scene(GALE);
    sc.card(A, Battlefield, "Test Last Reef");
    let mut s = Script::new(sc.build());
    s.cast(WIND).pass_all().tap("Test Last Reef", Green);
    assert_eq!(s.st.player(A).mana_pool.total(), 1);
}
#[test]
fn cr_603_7b_multiple_creations_stack_then_cleanup_ends_both() {
    let mut sc = scene(GALE);
    sc.card(A, Hand, WIND);
    sc.card(A, Battlefield, "Island");
    sc.card(B, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast(WIND)
        .pass_all()
        .cast(WIND)
        .pass_all()
        .tap("Island", Blue);
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    assert_eq!(s.st.delayed.len(), 2);
    for _ in 0..60 {
        if s.st.turn.active == B && s.who() == B {
            assert!(s.st.delayed.is_empty());
            s.tap("Island", Blue);
            assert_eq!(s.st.player(B).mana_pool.total(), 1);
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            _ => panic!("{:?}", s.kind()),
        };
    }
    panic!("never reached next turn");
}
#[test]
fn cr_603_7d_the_creating_controller_and_the_activator_can_differ() {
    let wind = GALE.replace("TriggeredActivator", "You");
    let mut sc = scene(&wind);
    sc.card(B, Battlefield, "Island");
    sc.card(B, Hand, "Test Two Signals");
    let mut s = Script::new(sc.build());
    s.cast(WIND).pass_all().pass();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::CastSpell { .. })));
    s.tap("Island", Blue);
    for p in [A, B] {
        assert_eq!(s.st.player(p).mana_pool.total(), 1);
    }
}
#[test]
fn reject_unlinked_or_incomplete_delayed_mana() {
    for bad in [
        GALE.replace("Produced$ U", "Produced$ Chosen"),
        GALE.replace("ValidCard$ Island", "ValidCard$ Land.AttachedBy"),
        GALE.replace("Static$ True", "Static$ False"),
        GALE.replace("TriggeredActivator", "Targeted"),
        GALE.replace("Amount$ 1", "Amount$ 1 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
