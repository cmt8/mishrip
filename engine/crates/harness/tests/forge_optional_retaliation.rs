//! D-2016. Optional damage on resolution after targets have been chosen.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hearth Watcher";
const WATCH:&str="Name:Test Hearth Watcher
ManaCost:3
Types:Creature Human
PT:2/8
T:Mode$ DamageDoneOnce | TriggerZones$ Battlefield | ValidTarget$ Creature.YouCtrl | ResolvedLimit$ 1 | OptionalDecider$ You | Execute$ Reply | TriggerDescription$ Text.
SVar:Reply:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Hits
SVar:Hits:TriggerCount$DamageAmount
Oracle:You may deal damage. Do this only once each turn.";
const WAVE: &str = "Name:Test Ashfall\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Hearth Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/3\nOracle:";
const BOUNCE: &str = "Name:Test Ash Slip\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, WAVE, CAT, BOUNCE], &[]),
        2016,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Ashfall", "Test Ashfall", "Test Ash Slip"]);
    sc
}

#[test]
fn waiting_triggers_share_one_action_but_each_needs_a_target() {
    for decline_first in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Hearth Cat");
        sc.card(B, Battlefield, "Test Hearth Cat");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
        assert!(
            text.contains("only once each turn")
                && text.contains("any target")
                && text.contains("that much"),
            "{text}"
        );
        s.cast("Test Ashfall").pass_all();
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        s.target_player(B).target_player(B);
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        if decline_first {
            s.pick("decline", |_, o| *o == OptionDesc::Decline);
            assert!(s.st.actions_taken_this_turn.is_empty());
            s.pass_all();
        }
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
        assert_eq!(s.st.actions_taken_this_turn.len(), 1);
        s.st = load_json(&save_json(&s.st)).unwrap();
        if !decline_first {
            s.pass_all();
        }
        assert_eq!(s.st.player(B).life, 38);
        assert!(s.st.stack.is_empty());
        s.cast("Test Ashfall").pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn an_illegal_target_leaves_the_action_available_even_for_a_self_hit() {
    let mut sc = scene();
    let cat = sc.card(B, Battlefield, "Test Hearth Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Ashfall").pass_all().target_object(cat);
    s.cast("Test Ash Slip")
        .target_object(cat)
        .pass_all()
        .pass_all();
    assert!(s.st.actions_taken_this_turn.is_empty());
    s.cast("Test Ashfall").pass_all().target(NAME).pass_all();
    s.pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.actions_taken_this_turn.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
}

#[test]
fn reject_other_limits_and_unmatched_sources_of_damage() {
    for bad in [
        WATCH.replace("ResolvedLimit$ 1", "ResolvedLimit$ 2"),
        WATCH.replace("OptionalDecider$ You | ", ""),
        WATCH.replace("NumDmg$ Hits", "NumDmg$ 4"),
        WATCH.replace("TriggerCount$DamageAmount", "TriggerCount$CounterAmount"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
