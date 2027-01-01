//! D-411. Invented scripts, see docs/rules-notes/d411-cycling-x.md.
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Exile, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BIRD: &str = "Name:Test Wren\nManaCost:no cost\nTypes:Creature Bird\nColors:blue\nPT:*/*\nK:Flying\nOracle:Flying";
const NAME: &str = "Test Watermill";
const MILL: &str = "Name:Test Watermill\nManaCost:5 U\nTypes:Artifact\nK:Cycling:X 1 U\n\
T:Mode$ Cycled | ValidCard$ Card.Self | Execute$ Make | TriggerDescription$ Text.\n\
SVar:Make:DB$ Token | TokenScript$ test_wren | TokenPower$ X | TokenToughness$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const RACK: &str = "Name:Test Millrace\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Cycling | Activator$ You | Amount$ 2 | Description$ Text.\nOracle:Text.";
const PULL: &str = "Name:Test Undertow\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Calm\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card,Emblem | TargetType$ Activated | SpellDescription$ Text.\nOracle:Text.";
fn setup(script: &str, lands: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[script, RACK, PULL, STOP], &[("test_wren", BIRD)]),
        411,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    sc.card(A, Hand, NAME);
    sc
}
fn bird(s: &Script, x: i32) {
    let token = s.find(A, Battlefield, "Test Wren").unwrap();
    let c = chars(&s.st, token);
    assert_eq!((c.power, c.toughness), (Some(x), Some(x)));
}
#[test]
fn cr_107_3e_use_the_announced_x_after_a_discount() {
    for reduced in [true, false] {
        let n = if reduced { 3 } else { 5 };
        let mut sc = setup(MILL, n);
        if reduced {
            sc.card(A, Battlefield, "Test Millrace");
        }
        let mut s = Script::new(sc.build());
        s.activate(NAME);
        assert!(player_view(&s.st, B).decision.is_none());
        let before = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Number(4)).is_err());
        assert_eq!(s.st.state_hash(), before);
        s.x(3).pay();
        assert_eq!(
            s.count(|e| matches!(e,Event::ManaPaid{amount,..}if *amount==n as u32)),
            1
        );
        assert_eq!(s.st.stack.len(), 2);
        assert!(s.st.stack.iter().all(|so| so.x == 3));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            bird(g, 3);
            assert!(g.find(A, Hand, "Forest").is_none());
            g.pass_all();
            assert!(g.find(A, Hand, "Forest").is_some());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_702_29c_countering_the_draw_and_moving_the_card_preserve_trigger_x() {
    let mut sc = setup(MILL, 4);
    sc.cards(A, Hand, &["Test Calm", "Test Undertow"]);
    let mut s = Script::new(sc.build());
    s.activate(NAME).x(2).pay();
    let activation = s.st.stack[0].id;
    let card = s.find(A, Graveyard, NAME).unwrap();
    s.cast("Test Calm")
        .target_object(activation)
        .pass_all()
        .cast("Test Undertow")
        .target_object(card)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    assert!(s.find(A, Hand, "Forest").is_none());
    bird(&s, 2);
}
#[test]
fn cr_702_29c_use_the_actual_destination_on_a_madness_discard() {
    let script = MILL.replace("K:Cycling:", "K:Madness:0\nK:Cycling:");
    let mut s = Script::new(setup(&script, 4).build());
    s.activate(NAME).x(2).pay();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    let i=s.options().iter().position(|o|matches!(o,OptionDesc::Trigger{ability,..}
        if matches!(s.st.catalog.ability(*ability),card_model::AbilityDef::Triggered{when:card_model::Trigger::Cycles{..},..}))).unwrap();
    s.respond(Response::Order(vec![1 - i, i])).pass_all();
    assert!(s.find(A, Exile, NAME).is_some());
    bird(&s, 2);
}
#[test]
fn cr_107_3a_zero_is_legal_and_the_zero_toughness_token_dies() {
    let mut s = Script::new(setup(MILL, 2).build());
    s.activate(NAME).x(0).pay().pass_all().pass_all();
    assert!(s.find(A, Battlefield, "Test Wren").is_none());
    assert!(s.find(A, Hand, "Forest").is_some());
}
#[test]
fn reject_unrelated_or_undefined_x() {
    let gain = MILL.replace(
        "Token | TokenScript$ test_wren | TokenPower$ X | TokenToughness$ X",
        "GainLife | LifeAmount$ X",
    );
    for bad in [
        gain.replace("Cycling:X", "Cycling:2"),
        gain.replace("Card.Self", "Card.YouOwn"),
        gain.replace("Count$xPaid", "Count$CardsInHand"),
        gain.replace("X 1 U", "X 1 U PayLife<1>"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
