//! D-503. See docs/rules-notes/d503-reflexive-x.md.
use engine_core::mana::ManaType::{Blue, Red};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Hand};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Dawn Spark";
const SPARK: &str = "Name:Test Dawn Spark\nManaCost:2 R\nTypes:Creature Elemental\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Fee | TriggerDescription$ Text.\n\
SVar:Fee:AB$ ImmediateTrigger | Cost$ X | Execute$ Hit | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Player | NumDmg$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const KILL: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const GAIN: &str = "Name:Test Balm\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:3\nTypes:Artifact\nS:Mode$ ManaConvert | ValidPlayer$ You | ManaConversion$ AnyType->AnyColor | Description$ Text.\nOracle:Text.";
const DRIP: &str = "Name:Test Droplet\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ R | RestrictValid$ Spell.Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[script, KILL, GAIN, LENS, DRIP], &[]),
        503,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, "Test Break");
    sc.card(B, Hand, "Test Balm");
    sc.card(A, Battlefield, NAME);
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn die(s: &mut Script) {
    s.cast("Test Break").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.stack[0].targets.iter().all(Vec::is_empty));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
}
fn accept(s: &mut Script, max: u32) {
    s.pick("pay", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max });
    assert!(player_view(&s.st, B).decision.is_none());
}
#[test]
fn cr_603_12_the_second_trigger_gets_targets_and_responses_after_payment() {
    let mut sc = scene(SPARK);
    sc.cards(A, Battlefield, &["Mountain", "Island", "Test Droplet"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("pay {X}. When you do"), "{text}");
    die(&mut s);
    accept(&mut s, 2);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Number(2))
            .tap("Mountain", Red)
            .tap("Island", Blue);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::ManaPaid {
                    player: A,
                    amount: 2,
                    ..
                }
            )),
            1
        );
        g.target_player(B);
        assert_eq!(g.st.stack.len(), 1);
        g.pass().cast("Test Balm").pass_all();
        assert_eq!(g.st.player(B).life, 24);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 22);
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn cr_118_5_zero_and_decline_are_distinct() {
    for pay in [false, true] {
        let mut s = Script::new(scene(SPARK).build());
        die(&mut s);
        if pay {
            accept(&mut s, 0);
            s.respond(Response::Number(0)).target_player(A).pass_all();
        } else {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(A).life, 20);
    }
}
#[test]
fn cr_106_6_only_eligible_mana_of_the_right_color() {
    let colored = SPARK
        .replace("Cost$ X |", "Cost$ X | XColor$ R |")
        .replace("Destination$ Any", "Destination$ Graveyard")
        .replace("ValidTgts$ Player", "ValidTgts$ Any");
    for convert in [false, true] {
        let mut sc = scene(&colored);
        sc.cards(A, Battlefield, &["Mountain", "Island", "Test Droplet"]);
        if convert {
            sc.card(A, Battlefield, "Test Lens");
        }
        let mut s = Script::new(sc.build());
        s.tap("Mountain", Red);
        die(&mut s);
        let n = if convert { 2 } else { 1 };
        accept(&mut s, n);
        s.respond(Response::Number(n))
            .pay()
            .target_player(B)
            .pass_all();
        assert_eq!(s.st.player(B).life, 20 - n as i32);
    }
}
#[test]
fn reject_ambiguous_prices() {
    for bad in [
        SPARK.replace("Cost$ X |", "Cost$ X | XColor$ ChosenColor |"),
        SPARK.replace("Cost$ X |", "Cost$ X X |"),
        SPARK.replace("Count$xPaid", "Count$YourLifeTotal"),
        SPARK.replace(
            "Cost$ X |",
            "Cost$ X | RememberObjects$ TriggeredCardLKICopy |",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2214. X and the entering permanent are fixed independently.
const COACH:&str="Name:Test Copper Coach
ManaCost:2
Types:Creature Human
PT:1/3
T:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Pay
SVar:Pay:AB$ ImmediateTrigger | Cost$ X | Execute$ Prize | RememberObjects$ TriggeredCardLKICopy
SVar:Prize:DB$ PutCounter | Defined$ DelayTriggerRememberedLKI | CounterType$ P1P1 | CounterNum$ X
SVar:X:Count$xPaid
Oracle:You may pay {X}. When you do, put X +1/+1 counters on that creature.";
const PUPIL: &str = "Name:Test Copper Pup\nManaCost:0\nTypes:Creature Dog\nPT:1/1\nOracle:";
const ECHO: &str = "Name:Test Copper Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Triggered.YouCtrl | ValidTgts$ Card\nOracle:Copy target triggered ability you control.";
const BLINK: &str = "Name:Test Copper Flash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Back\nSVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\nSVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
#[test]
fn entry_payment_creates_a_separate_untargeted_trigger_on_the_same_object() {
    for action in ["decline", "zero", "copy", "blink", "source"] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[COACH, PUPIL, ECHO, BLINK, KILL], &[]),
            2214,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 9);
        }
        sc.turn(A, Step::PrecombatMain);
        let coach = sc.card(A, Battlefield, "Test Copper Coach");
        sc.cards(A, Battlefield, &["Island", "Island"]);
        sc.cards(
            A,
            Hand,
            &[
                "Test Copper Pup",
                "Test Copper Echo",
                "Test Copper Flash",
                "Test Break",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Pup").pay().pass_all().pass_all();
        let pup = s.find(A, Battlefield, "Test Copper Pup").unwrap();
        if action == "decline" {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(s.st.stack.is_empty());
            continue;
        }
        accept(&mut s, 2);
        let x = if action == "zero" { 0 } else { 2 };
        s.respond(Response::Number(x));
        for _ in 0..x {
            s.tap("Island", Blue);
        }
        assert_eq!(s.st.stack.len(), 1);
        assert!(s.st.stack[0].all_targets().next().is_none());
        let trigger = s.st.stack[0].id;
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            match action {
                "copy" => {
                    g.cast("Test Copper Echo")
                        .target_object(trigger)
                        .pay()
                        .pass_all()
                        .pass_all();
                }
                "blink" => {
                    g.cast("Test Copper Flash")
                        .target_object(pup)
                        .pay()
                        .pass_all()
                        .pass_all()
                        .pick("second", |_, o| *o == OptionDesc::Decline);
                }
                "source" => {
                    g.cast("Test Break").target_object(coach).pay().pass_all();
                }
                _ => {}
            }
            g.pass_all();
            let current = g.find(A, Battlefield, "Test Copper Pup").unwrap();
            assert_eq!(current != pup, action == "blink");
            assert_eq!(
                g.st.object(current)
                    .counters_of(card_model::CounterKind::PlusOne),
                match action {
                    "copy" => 4,
                    "source" => 2,
                    _ => 0,
                }
            );
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
    for bad in [
        COACH.replace("CounterNum$ X", "CounterNum$ 1"),
        COACH.replace("DelayTriggerRememberedLKI", "Self"),
        COACH.replace("Count$xPaid", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
