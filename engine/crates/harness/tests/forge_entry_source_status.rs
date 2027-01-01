//! D-930. CR 110.5, 603.4, 608.2a and 608.2h.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId, layers::controller_of, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Hatchery";
const WATCH: &str = "Name:Test Hatchery\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.!token | TriggerZones$ Battlefield | Execute$ Hatch | PresentDefined$ Self | IsPresent$ Card.untapped | TriggerDescription$ Text.\n\
 SVar:Hatch:DB$ Token | TokenOwner$ TriggeredCardController | TokenScript$ test_moss_frog\nOracle:Whenever a nontoken creature enters, if this artifact is untapped, that creature's controller creates a token.";
const TOKEN: &str =
    "Name:Test Moss Frog\nManaCost:no cost\nColors:green\nTypes:Creature Frog\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Moss Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/3\nOracle:Text.";
const TAP: &str = "Name:Test Moss Fall\nManaCost:0\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const UNTAP: &str = "Name:Test Moss Lift\nManaCost:0\nTypes:Instant\nA:SP$ Untap | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Moss Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Moss Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[watch, FOX, TAP, UNTAP, TAKE, BREAK],
            &[("test_moss_frog", TOKEN)],
        ),
        930,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.cards(
        B,
        Hand,
        &[
            "Test Moss Fox",
            "Test Moss Fall",
            "Test Moss Lift",
            "Test Moss Dust",
        ],
    );
    sc.card(A, Hand, "Test Moss Theft");
    sc
}
fn tokens(s: &Script) -> Vec<PlayerId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).is_token)
        .map(|id| controller_of(&s.st, id))
        .collect()
}
#[test]
fn only_a_source_with_the_right_status_triggers_and_status_is_rechecked() {
    for (status, answer) in [("untapped", "Test Moss Fall"), ("tapped", "Test Moss Lift")] {
        let mut sc = scene(&WATCH.replace("untapped", status));
        let ids = sc.cards(A, Battlefield, &[NAME, NAME]);
        sc.tapped(ids[0]);
        let expected = ids[usize::from(status == "untapped")];
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(expected)).join(" ");
        assert!(
            text.contains(&format!("if this artifact is {status}")),
            "{text}"
        );
        s.cast("Test Moss Fox").pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        restored.pass_all();
        assert_eq!(tokens(&restored), vec![B]);
        assert!(restored.st.stack.is_empty());
        s.cast(answer)
            .target_object(expected)
            .pay()
            .pass_all()
            .pass_all();
        assert!(tokens(&s).is_empty());
    }
}
#[test]
fn a_departed_source_uses_its_status_as_it_left() {
    for tap in [false, true] {
        let mut sc = scene(WATCH);
        let source = sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Moss Fox").pass_all();
        if tap {
            s.cast("Test Moss Fall")
                .target_object(source)
                .pay()
                .pass_all();
        }
        s.cast("Test Moss Dust")
            .target_object(source)
            .pay()
            .pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(tokens(&s).len(), usize::from(!tap));
    }
}
#[test]
fn use_the_new_or_last_controller_of_the_entering_creature() {
    for destroy in [false, true] {
        let mut sc = scene(WATCH);
        sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.cast("Test Moss Fox").pass_all();
        let fox = s.find(B, Battlefield, "Test Moss Fox").unwrap();
        s.pass()
            .cast("Test Moss Theft")
            .target_object(fox)
            .pay()
            .pass_all();
        if destroy {
            s.cast("Test Moss Dust").target_object(fox).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(tokens(&s), vec![A]);
    }
}
#[test]
fn unrelated_status_or_unsupported_condition_stays_blocked() {
    for bad in [
        WATCH.replace("PresentDefined$ Self", "PresentDefined$ TriggeredCard"),
        WATCH.replace(
            "IsPresent$ Card.untapped",
            "IsPresent$ Card.untapped | PresentCompare$ GE2",
        ),
        WATCH.replace(
            "IsPresent$ Card.untapped",
            "IsPresent$ Card.untapped | NoResolvingCheck$ True",
        ),
        WATCH.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
