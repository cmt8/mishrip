//! D-2120. See docs/rules-notes/d2120-additional-draw-triggers.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Echo Scribe";
const ECHO:&str="Name:Test Echo Scribe
ManaCost:2 U
Types:Creature Wizard
PT:1/4
S:Mode$ Panharmonicon | ValidMode$ Drawn | ValidCard$ Permanent.YouCtrl | Description$ Text.
T:Mode$ Drawn | ValidPlayer$ Player | Number$ 2 | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.
SVar:Rise:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const GIFT: &str = "Name:Test Echo Gift\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 3 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const MEND: &str = "Name:Test Echo Mend\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Echo Lock\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
const MIXED:&str="Name:Test Echo Lamp
ManaCost:2
Types:Creature Spirit
PT:2/2
T:Mode$ LifeGained | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.
T:Mode$ Drawn | ValidPlayer$ Player.Active | Number$ 2 | TriggerZones$ Battlefield | Execute$ Rise | Secondary$ True | TriggerDescription$ Text.
SVar:Rise:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1
Oracle:Text.";
const EXTRA: &str = "Name:Test Echo Mirror\nManaCost:2\nTypes:Artifact\nS:Mode$ Panharmonicon | ValidMode$ Drawn | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const TARGET: &str = "Name:Test Echo Arrow\nManaCost:2\nTypes:Artifact\nT:Mode$ Drawn | ValidPlayer$ You | Number$ 2 | TriggerZones$ Battlefield | Execute$ Hit | TriggerDescription$ Text.\nSVar:Hit:DB$ DealDamage | ValidTgts$ Player | NumDmg$ 3\nOracle:Text.";
fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[ECHO, GIFT, MEND, LOCK, EXTRA, extra], &[]),
        2120,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(
        A,
        Hand,
        &["Test Echo Gift", "Test Echo Gift", "Test Echo Mend"],
    );
    sc
}
fn order(s: &mut Script) {
    while s.kind() == ChoiceKind::OrderTriggers {
        let n = s.options().len();
        s.respond(Response::Order((0..n).collect()));
    }
}
fn done(s: &mut Script) {
    while !s.st.stack.is_empty() {
        s.pass_all();
    }
}
#[test]
fn each_effect_adds_one_to_its_own_and_other_controlled_draw_triggers() {
    for who in [A, B] {
        let mut sc = scene(MIXED);
        let one = sc.card(A, Battlefield, NAME);
        let two = sc.card(A, Battlefield, NAME);
        let theirs = sc.card(B, Battlefield, "Test Echo Lamp");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(one)).join(" ");
        assert!(
            text.contains("a player drawing a card") && text.contains("permanent you control"),
            "{text}"
        );
        s.cast("Test Echo Gift").target_player(who).pass_all();
        order(&mut s);
        assert_eq!(s.st.stack.len(), 6 + usize::from(who == A));
        done(&mut s);
        for id in [one, two] {
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
        }
        assert_eq!(
            s.st.object(theirs).counters_of(CounterKind::PlusOne),
            u32::from(who == A)
        );
        s.cast("Test Echo Gift").target_player(who).pass_all();
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn identify_the_matching_event_of_a_single_ability() {
    let mut sc = scene(MIXED);
    sc.card(A, Battlefield, "Test Echo Mirror");
    let lamp = sc.card(A, Battlefield, "Test Echo Lamp");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Mend").pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all()
        .cast("Test Echo Gift")
        .target_player(A)
        .pass_all();
    order(&mut s);
    assert_eq!(s.st.stack.len(), 2);
    done(&mut s);
    assert_eq!(s.st.object(lamp).counters_of(CounterKind::PlusOne), 3);
}
#[test]
fn separate_targets_survive_reload_and_a_draw_limit_prevents_the_second_draw() {
    for limit in [false, true] {
        let mut sc = scene(TARGET);
        sc.cards(A, Battlefield, &["Test Echo Mirror", "Test Echo Arrow"]);
        if limit {
            sc.card(B, Battlefield, "Test Echo Lock");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Echo Gift").target_player(A).pass_all();
        if limit {
            assert_eq!(s.st.player(A).drawn_this_turn, 1);
            assert!(s.st.stack.is_empty());
            continue;
        }
        order(&mut s);
        s.target_player(B);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.target_player(A).pass_all().pass_all();
            for p in [A, B] {
                assert_eq!(g.st.player(p).life, 37);
            }
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn limits_apply_before_additional_instances() {
    let once = TARGET.replace("Number$ 2", "ActivationLimit$ 1");
    let mut sc = scene(&once);
    sc.cards(A, Battlefield, &["Test Echo Mirror", "Test Echo Arrow"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Gift")
        .target_player(A)
        .pass_all()
        .target_player(B)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(B).life, 37);
}
#[test]
fn unsupported_cause_conditions_are_not_discarded() {
    for text in [
        ECHO.replace(
            "ValidMode$ Drawn",
            "ValidMode$ Drawn | ValidCause$ Card.YouOwn",
        ),
        ECHO.replace(
            "ValidMode$ Drawn",
            "ValidMode$ Drawn | ValidPlayer$ Opponent",
        ),
        ECHO.replace("ValidMode$ Drawn", "ValidMode$ Drawn | Origin$ Library"),
        ECHO.replace("ValidMode$ Drawn", "ValidMode$ Drawn,LifeGained"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
