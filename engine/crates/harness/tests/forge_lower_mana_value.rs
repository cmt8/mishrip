//! D-456. See docs/rules-notes/d456-lower-mana-value.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId,
    stack::Target,
    testing::Scenario,
    zones::Zone::{Battlefield, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test Copper Owl\nManaCost:4\nTypes:Artifact Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ Recall | TriggerDescription$ Text.\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Artifact.Other+YouCtrl | TriggerZones$ Battlefield | Execute$ Recall | Secondary$ True | TriggerDescription$ Text.\n\
 SVar:Recall:DB$ ChangeZone | ValidTgts$ Artifact.cmcLTCost+YouCtrl | Origin$ Graveyard | Destination$ Hand\n\
 SVar:Cost:TriggeredCard$CardManaCost\n\
 Oracle:Whenever this creature or another artifact you control is put into a graveyard from the battlefield, return target artifact card in your graveyard with lesser mana value to your hand.";
const KILL: &str = "Name:Test Copper Rust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Copper Dust\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Copper Ray\nManaCost:0\nTypes:Artifact\nA:AB$ CopySpellAbility | Cost$ T | TargetType$ Triggered.YouCtrl | ValidTgts$ Card,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target triggered ability you control. You may choose new targets for the copy.";
const FREE: &str = "Test Copper Chime";
const TWO: &str = "Test Copper Bell";
const THREE: &str = "Test Copper Clock";
const FOUR: &str = "Test Copper Chain";
const OWL: &str = "Test Copper Owl";

fn scene() -> Scenario {
    let item = |name, cost| format!("Name:{name}\nManaCost:{cost}\nTypes:Artifact\nOracle:");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WATCH,
                KILL,
                EXILE,
                COPY,
                &item(FREE, 0),
                &item(TWO, 2),
                &item(THREE, 3),
                &item(FOUR, 4),
            ],
            &[],
        ),
        456,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &[OWL, "Test Copper Ray"]);
    sc.cards(A, Hand, &["Test Copper Rust", "Test Copper Dust"]);
    sc.cards(A, Graveyard, &[FREE, TWO, THREE, FOUR, "Forest"]);
    sc.card(B, Graveyard, TWO);
    sc
}

fn announced(item: &str) -> Script {
    let mut sc = scene();
    if item != OWL {
        sc.card(A, Battlefield, item);
    }
    let mut s = Script::new(sc.build());
    s.cast("Test Copper Rust").target(item).pay().pass_all();
    s
}

fn legal(s: &Script) -> Vec<String> {
    let mut names = s
        .options()
        .iter()
        .map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => {
                assert_eq!(s.st.object(*id).owner, A);
                s.name(*id)
            }
            other => panic!("unexpected {other:?}"),
        })
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn each_departure_uses_its_own_mana_value_and_the_comparison_is_strict() {
    for (item, mut names) in [
        (OWL, vec![FREE, TWO, THREE]),
        (THREE, vec![FREE, TWO]),
        (TWO, vec![FREE]),
        (FREE, vec![]),
    ] {
        let mut s = announced(item);
        if names.is_empty() {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert!(s.st.stack.is_empty());
            continue;
        }
        names.sort();
        assert_eq!(legal(&s), names);
        s.target(FREE).pass_all();
        assert!(s.find(A, Hand, FREE).is_some());
    }
}

#[test]
fn the_trigger_still_uses_the_old_permanent_after_its_card_leaves_the_graveyard() {
    let mut s = announced(OWL);
    let owl = s.find(A, Graveyard, OWL).unwrap();
    let text = rules_text(s.st.card_def(owl)).join(" ");
    assert!(text.contains("lesser mana value"), "{text}");
    s.target(THREE)
        .cast("Test Copper Dust")
        .target_object(owl)
        .pay()
        .pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    saved.pass_all();
    assert!(s.find(A, Hand, THREE).is_some());
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn an_illegal_target_stops_the_return() {
    let mut s = announced(OWL);
    let two = s.find(A, Graveyard, TWO).unwrap();
    s.target_object(two)
        .cast("Test Copper Dust")
        .target_object(two)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
    assert!(s.find(A, Hand, TWO).is_none());
}

#[test]
fn copying_and_changing_targets_preserves_the_limit() {
    let mut s = announced(THREE);
    s.target(FREE);
    let trigger = s.st.stack[0].id;
    s.activate("Test Copper Ray")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert_eq!(legal(&s), [TWO.to_string(), FREE.to_string()]);
    s.target(TWO).pass_all().pass_all();
    assert!(s.find(A, Hand, FREE).is_some());
    assert!(s.find(A, Hand, TWO).is_some());
}

#[test]
fn no_departure_no_variable_bound() {
    for bad in [
        WATCH.replace("cmcLTCost", "cmcLECost"),
        WATCH.replace("TriggeredCard$CardManaCost", "Count$CardManaCost"),
        WATCH.replace("cmcLTCost+YouCtrl", "cmcLTCost+OppCtrl"),
        WATCH.replace(
            "Origin$ Battlefield | Destination$ Graveyard",
            "Origin$ Any | Destination$ Battlefield",
        ),
        WATCH.replace("with lesser mana value", "with equal mana value"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn simultaneous_departures_keep_distinct_targets_in_either_order() {
    let item = |name, cost| format!("Name:{name}\nManaCost:{cost}\nTypes:Artifact\nOracle:");
    let sweep = "Name:Test Copper Storm\nManaCost:0\nTypes:Instant\nA:SP$ DestroyAll | ValidCards$ Artifact | SpellDescription$ Text.\nOracle:Text.";
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(
                &[WATCH, sweep, &item(FREE, 0), &item(TWO, 2), &item(THREE, 3)],
                &[],
            ),
            456,
        );
        sc.cards(A, Battlefield, &[OWL, THREE]);
        sc.cards(A, Graveyard, &[FREE, TWO]);
        sc.card(A, Hand, "Test Copper Storm");
        let mut s = Script::new(sc.build());
        s.cast("Test Copper Storm")
            .pay()
            .pass_all()
            .keep_graveyard_order();
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        s.respond(engine_core::Response::Order(order));
        let mut limits = Vec::new();
        for _ in 0..2 {
            let limit =
                s.st.stack
                    .last()
                    .unwrap()
                    .subject_lki
                    .as_ref()
                    .unwrap()
                    .mana_value();
            let mut expected = vec![FREE, TWO];
            if limit == 4 {
                expected.push(THREE);
            }
            expected.sort();
            assert_eq!(legal(&s), expected);
            limits.push(limit);
            s.target(if limit == 4 { THREE } else { TWO });
        }
        limits.sort();
        assert_eq!(limits, [3, 4]);
        s.pass_all().pass_all();
        assert!(s.find(A, Hand, TWO).is_some());
        assert!(s.find(A, Hand, THREE).is_some());
    }
}
